from PIL import Image
import numpy as np
W,H=6000,4000
x=np.linspace(0,255,W,dtype=np.uint8); y=np.linspace(0,255,H,dtype=np.uint8)[:,None]
arr=np.zeros((H,W,3),dtype=np.uint8); arr[:,:,0]=x[None,:]; arr[:,:,1]=y; arr[:,:,2]=np.uint8(128)
Image.fromarray(arr).save(r"<repo-root>\.s0_samples\sample_24mp.jpg", quality=85)
print("saved")