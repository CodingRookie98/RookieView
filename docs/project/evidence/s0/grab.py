from PIL import ImageGrab
import numpy as np, sys
img=ImageGrab.grab()
img.save(sys.argv[1])
a=np.asarray(img)
print("shape",a.shape,"mean",a.mean(axis=(0,1)).round(1).tolist(),"std",a.std(axis=(0,1)).round(1).tolist(),"unique",len(np.unique(a.reshape(-1,3),axis=0)))