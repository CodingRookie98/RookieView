// SPDX-License-Identifier: GPL-3.0-only
//! Update manifest check, background download, apply/restart, and exit auto-apply orchestration
//! extracted from `shell_effects.rs`.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use gpui::{AsyncApp, Context, WeakEntity};
use rv_core::{UpdateCheckOutcome, UpdateDownloadProgress, UpdateInfo, UpdateState, ViewerSession};

use super::{HostPlatform, ViewerShell, persist_config_for_session};
use crate::shell::{UpdateDownloadEvent, UpdateDownloadHandle};

impl ViewerShell {
    pub(super) fn start_initial_update_listener(
        &mut self,
        rx: Receiver<UpdateCheckOutcome>,
        cx: &mut Context<Self>,
    ) {
        self.update.initial_update_task = Some(cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let state = cx
                    .background_executor()
                    .spawn(async move { rx.recv().ok() })
                    .await;
                if let Some(outcome) = state {
                    let _ = this.update(cx, |view, cx| {
                        view.handle_update_check_result(outcome, cx);
                    });
                }
            },
        ));
    }

    pub(super) fn spawn_update_check(&mut self, manual: bool, cx: &mut Context<Self>) {
        let Some(service) = self.update_service.clone() else {
            return;
        };
        let cfg = self.session.config().clone();
        self.update.update_task = Some(cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let state = cx
                    .background_executor()
                    .spawn(async move { service.check_updates(&cfg, manual) })
                    .await;
                let _ = this.update(cx, |view, cx| {
                    view.handle_update_check_result(state, cx);
                });
            },
        ));
    }

    pub(super) fn handle_update_check_result(
        &mut self,
        outcome: UpdateCheckOutcome,
        cx: &mut Context<Self>,
    ) {
        let _ = apply_update_check_persistence(&mut self.session, &outcome, self.host.as_ref());
        let current_state = self.session.snapshot().update.state.clone();
        if matches!(
            current_state,
            UpdateState::Downloading(_) | UpdateState::ReadyToInstall(_)
        ) {
            // Never let an in-flight or background check overwrite an active download or
            // a verified update that is waiting for Restart & Update.
            cx.notify();
            return;
        }
        if let UpdateState::Available(info) = &outcome.state {
            self.ui_state.update_info = Some(info.clone());
        }
        self.set_verified_update(None);
        self.session.on_update_state(outcome.state);
        if self.session.config().update_mode.auto_download()
            && self
                .update_service
                .as_ref()
                .is_some_and(|service| service.can_start_download())
            && matches!(
                self.session.snapshot().update.state,
                UpdateState::Available(_)
            )
        {
            self.spawn_update_download(cx);
        }
        cx.notify();
    }

    pub(super) fn spawn_update_download(&mut self, cx: &mut Context<Self>) {
        if self.update.update_cancel.is_some() {
            return;
        }
        if !matches!(
            self.session.snapshot().update.state,
            UpdateState::Available(_) | UpdateState::Failed(_)
        ) {
            return;
        }
        let Some(info) = self.ui_state.update_info.clone() else {
            return;
        };
        let Some(service) = self.update_service.clone() else {
            self.session.on_update_state(UpdateState::Failed(
                "Update downloader is not available.".to_owned(),
            ));
            cx.notify();
            return;
        };
        if !service.can_start_download() {
            self.session.on_update_state(UpdateState::Failed(
                "Update downloader is not available.".to_owned(),
            ));
            cx.notify();
            return;
        }
        let cfg = self.session.config().clone();
        let handle = match service.start_download(&cfg, &info) {
            Ok(handle) => handle,
            Err(err) => {
                self.session.on_update_state(UpdateState::Failed(err));
                cx.notify();
                return;
            }
        };
        let UpdateDownloadHandle { events, cancel } = handle;
        self.update.update_cancel = Some(Arc::clone(&cancel));
        self.set_verified_update(None);
        self.session
            .on_update_state(UpdateState::Downloading(UpdateDownloadProgress {
                version: info.version,
                downloaded_bytes: 0,
                total_bytes: 0,
            }));
        cx.notify();
        self.update.update_download_task = Some(cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(40))
                        .await;
                    let mut batch = Vec::new();
                    let mut terminal = false;
                    let mut disconnected = false;
                    loop {
                        match events.try_recv() {
                            Ok(event) => {
                                let is_terminal = matches!(
                                    event,
                                    UpdateDownloadEvent::Verified { .. }
                                        | UpdateDownloadEvent::Failed(_)
                                        | UpdateDownloadEvent::Cancelled
                                );
                                batch.push(event);
                                if is_terminal {
                                    terminal = true;
                                    break;
                                }
                            }
                            Err(TryRecvError::Empty) => break,
                            Err(TryRecvError::Disconnected) => {
                                disconnected = true;
                                break;
                            }
                        }
                    }
                    if disconnected && !terminal {
                        batch.push(UpdateDownloadEvent::Failed(
                            "Update download stopped unexpectedly.".to_owned(),
                        ));
                        terminal = true;
                    }
                    if !batch.is_empty()
                        && this
                            .update(cx, |view, cx| {
                                for event in batch {
                                    view.handle_update_download_event(event, cx);
                                }
                            })
                            .is_err()
                    {
                        return;
                    }
                    if terminal {
                        return;
                    }
                }
            },
        ));
    }

    pub(super) fn cancel_update_download(&mut self, cx: &mut Context<Self>) {
        if let Some(cancel) = &self.update.update_cancel {
            cancel.store(true, Ordering::SeqCst);
            cx.notify();
        }
    }

    pub(super) fn handle_update_download_event(
        &mut self,
        event: UpdateDownloadEvent,
        cx: &mut Context<Self>,
    ) {
        let progress_tick = match event {
            UpdateDownloadEvent::Progress {
                version,
                downloaded_bytes,
                total_bytes,
            } => {
                self.session
                    .on_update_state(UpdateState::Downloading(UpdateDownloadProgress {
                        version,
                        downloaded_bytes,
                        total_bytes,
                    }));
                Some((downloaded_bytes, total_bytes))
            }
            UpdateDownloadEvent::Verified { version } => {
                self.update.update_cancel = None;
                if let Some(info) = self
                    .ui_state
                    .update_info
                    .clone()
                    .filter(|info| info.version == version)
                {
                    self.set_verified_update(Some(info.clone()));
                    self.session
                        .on_update_state(UpdateState::ReadyToInstall(info));
                }
                None
            }
            UpdateDownloadEvent::Failed(err) => {
                self.update.update_cancel = None;
                self.set_verified_update(None);
                self.session.on_update_state(UpdateState::Failed(err));
                None
            }
            UpdateDownloadEvent::Cancelled => {
                self.update.update_cancel = None;
                self.set_verified_update(None);
                if let Some(info) = self.ui_state.update_info.clone() {
                    self.session.on_update_state(UpdateState::Available(info));
                } else {
                    self.session.on_update_state(UpdateState::Idle);
                }
                None
            }
        };
        if let Some(view) = self.update_modal.as_ref() {
            view.update(cx, |view, child_cx| match progress_tick {
                Some((downloaded_bytes, total_bytes)) => {
                    view.on_download_progress(downloaded_bytes, total_bytes, child_cx);
                }
                None => view.notify_update(child_cx),
            });
        } else {
            cx.notify();
        }
    }

    fn current_update_info(&self) -> Option<UpdateInfo> {
        self.ui_state
            .update_info
            .clone()
            .or_else(|| match self.session.snapshot().update.state {
                UpdateState::ReadyToInstall(info) | UpdateState::Available(info) => {
                    Some(info.clone())
                }
                _ => None,
            })
    }

    pub(super) fn set_verified_update(&self, info: Option<UpdateInfo>) {
        if let Some(service) = &self.update_service {
            service.set_verified_update(info);
        }
    }

    pub(super) fn apply_update_and_restart(&mut self, cx: &mut Context<Self>) {
        let Some(info) = self.current_update_info() else {
            return;
        };
        let Some(service) = self.update_service.clone() else {
            self.session.on_update_state(UpdateState::Failed(
                "Update installer is not available.".to_owned(),
            ));
            cx.notify();
            return;
        };
        let cfg = self.session.config().clone();
        match service.apply_update(&cfg, &info) {
            Ok(true) => {
                self.update.skip_next_exit_auto_apply = true;
                self.update.update_cancel = None;
                self.set_verified_update(None);
                cx.quit();
            }
            Ok(false) => cx.notify(),
            Err(err) => {
                self.set_verified_update(None);
                self.session.on_update_state(UpdateState::Failed(err));
                cx.notify();
            }
        }
    }

    pub(super) fn restart_app_now(&mut self, cx: &mut Context<Self>) {
        let Some(service) = self.update_service.clone() else {
            return;
        };
        let cfg = self.session.config().clone();
        match service.restart_app(&cfg) {
            Ok(true) => {
                self.update.skip_next_exit_auto_apply = true;
                self.update.update_cancel = None;
                self.set_verified_update(None);
                cx.quit();
            }
            Ok(false) => cx.notify(),
            Err(err) => {
                self.show_ui_toast(err, cx);
            }
        }
    }

    pub(super) fn try_auto_apply_on_exit(&mut self) -> bool {
        if std::mem::take(&mut self.update.skip_next_exit_auto_apply) {
            return false;
        }
        let Some(service) = self.update_service.clone() else {
            return false;
        };
        if !service.can_auto_apply_on_exit()
            || !self.session.config().update_mode.auto_apply_on_exit()
        {
            return false;
        }
        let cfg = self.session.config().clone();
        let Some(result) = service.try_auto_apply_on_exit(&cfg) else {
            return false;
        };
        match result {
            Ok(true) => {
                self.session.on_update_state(UpdateState::Idle);
                true
            }
            _ => false,
        }
    }
}

/// Apply update-check bookkeeping to the session and persist the disk-safe config.
/// Returns `true` when the outcome attempted a check and was persisted.
pub fn apply_update_check_persistence(
    session: &mut ViewerSession,
    outcome: &UpdateCheckOutcome,
    host: &dyn HostPlatform,
) -> bool {
    if !outcome.attempted {
        return false;
    }
    let mut next_cfg = session.config().clone();
    next_cfg.last_update_check_unix_secs = outcome.checked_at_unix_secs;
    next_cfg.update_fail_count = outcome.next_fail_count;
    next_cfg.update_backoff_until_unix_secs = outcome.next_backoff_until_unix_secs;
    session.apply_config(next_cfg);
    persist_config_for_session(session, host);
    true
}
