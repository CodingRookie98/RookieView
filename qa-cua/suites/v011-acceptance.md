# CUA 剧本：v0.1.1 增量验收（交互补齐 + 图标 + 结构/注册表专项）

> **适用时机**：`v0.1.1` 发版前（方案 B：BL-026/010/012/034 + BL-035 首期 + BL-036 Stage 1）。按 [verification-policy.md](../../docs/project/verification-policy.md) 聚焦本轮改动切片 + 1 条 Esc 退出冒烟；不得冒充全量 A–J Tier 3。
> **测试载体**：便携版隔离目录（`portable.flag` + `data/config.json`），不触碰用户安装数据；截图与原始记录写 `qa-cua/runs/<date>-v011/`（gitignored）。
> **素材**：`docs/assets/demo/*.jpg` 副本注入 EXIF（含一张 GPS，不同 DateTimeOriginal），`animated_2frames.gif`，目标 Photo Folder 目录。

## 用例清单

| ID | 验收点 | 判据 |
| :--- | :--- | :--- |
| P1 | 便携启动 + 顶栏/标题栏/菜单栏图标（Dark） | 便携目录启动 `rookieview.exe album/01-paris-2021.jpg`，窗口显示、标题 `[1/6]`，顶栏 File/EXIF/GPS 与窗口按钮为单色线性图标且对齐正常 |
| P2 | GPS 打开地图 | 当前图为 GPS 图 → 点 GPS，默认浏览器打开 OpenStreetMap 坐标页；切到无 GPS 图再点 GPS → 出现无 GPS 提示 toast，不打开链接 |
| P3 | Scrubber 点击与拖拽 | 悬停底缘出现底栏与进度条；从左拖到右，标题索引连续变化到末张；点击中段跳到对应索引；释放后停止跳转 |
| P4 | Sort 日期排序 | 打开 Group/Sort 面板：Date taken 升序/降序、Date created 升序/降序各自可选中，顺序符合素材 EXIF/创建时间；当前选中图保持 |
| P5 | Photo Folder Copy/Move/Open | 面板显示槽位行 + Move/Open 按钮；Copy 目标出现副本且源保留；Move 后源目录文件消失、目标目录出现、标题刷新到相邻图并 toast；重名再次 Move 报错不覆盖；Open 用资源管理器打开目标目录 |
| P6 | BL-010 OSD 复位 | Ctrl+滚轮缩放出现右上 `N%` OSD；点击底栏 `1:1` 或百分比（Fit）后旧百分比 OSD 不再残留 |
| P7 | BL-012 窄窗 EXIF 与更新提示 | 520px 窄窗同时有更新提示条与 EXIF 浮层时不重叠（离线无法触发 Available 提示条时记 BLOCKED，以单测/代码审查为证） |
| P8 | 图标替换全覆盖（Dark/Light） | 右键菜单 7 快捷图标 + 行、EXIF 浮层 3 钮、菜单关闭、底栏、动画条（打开 GIF）、About/导航器/书签/Photo Folder 关闭按钮均为单色 SVG；切 Light/Dark 图标随主题着色、无 Emoji/缺字方框 |
| P9 | 保持既有行为与 Esc 退出 | 普通翻页/缩放/右键菜单/EXIF 浮层正常；Esc 后进程退出码 0、无残留 |
| R1 | 安装器注册表 QA（脚本） | `scripts/qa/v011-shell-registration.ps1` 19/19 PASS（真实静默安装/卸载、reg query、默认值保持、便携零写入） |
| R2 | Explorer 级联菜单目视（可选） | 安装版文件右键/Shift+F10 出现 `RookieView >` 级联；Win11 主菜单“显示更多选项”或旧菜单可见；若桌面交互受阻记 BLOCKED 并附原因 |
| W1 | WSL2 K1 | `ubuntu_dev` 原生 ext4 工作区 fmt/clippy/test/release build 全 Exit 0（跨平台构建与测试） |

## 记录要求

逐项记录 PASS/FAIL/BLOCKED + 截图相对路径；FAIL 必须附复现步骤；BLOCKED 必须写客观阻碍与环境事实。最终结果汇入 `docs/project/acceptance-v0.1.1.md`。
