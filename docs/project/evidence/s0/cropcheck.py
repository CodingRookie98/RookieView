from PIL import ImageGrab
import sys
l,t,r,b=map(int,sys.argv[1:5])
im=ImageGrab.grab(bbox=(l,t,r,b)).convert('RGB')
import numpy as np
a=np.asarray(im)
print('crop',im.size,'mean',a.mean(axis=(0,1)).round(1).tolist(),'std',a.std(axis=(0,1)).round(1).tolist(),'topleft',a[5,5].tolist(),'center',a[a.shape[0]//2,a.shape[1]//2].tolist())
im.save(r'<repo-root>\.s0_samples\screenshot_24mp_crop.png')