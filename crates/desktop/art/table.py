"Surfaces for the hideout table: circuit boards, etched glass, scuffs, stickers. All our own drawing."
from PIL import Image, ImageDraw, ImageFont, ImageFilter, ImageChops
import numpy as np, random, math, glob
random.seed(8); np.random.seed(8); O='dtex/'; import os; os.makedirs(O,exist_ok=True)
FB=[f for f in glob.glob('/usr/share/fonts/**/*.ttf',recursive=True)]; bold=next((f for k in('Inter','DejaVuSans-Bold.','LiberationSans-Bold.') for f in FB if k in f and 'Bold' in f and 'Italic' not in f and 'Oblique' not in f),FB[0]); mono=next((f for f in FB if 'Mono' in f and 'Bold' in f and 'Obl' not in f and 'Ital' not in f),bold)
font=lambda s,f=bold: ImageFont.truetype(f,s)
def noise(w,h,o=5,base=4,seed=0):
    r=np.random.RandomState(seed); a=np.zeros((h,w)); t=0
    for i in range(o): k=base*2**i; g=r.rand(max(2,k*h//w+1),k+1); a+=np.asarray(Image.fromarray((g*255).astype('uint8')).resize((w,h),Image.BICUBIC),float)/255*.55**i; t+=.55**i
    return a/t
def pcb(name,w,h,base,trace,n,step=16,glow=(255,20,110),g_n=26,chips=16):
    im=Image.new('RGB',(w,h),base); d=ImageDraw.Draw(im); gl=Image.new('RGB',(w,h)); gd=ImageDraw.Draw(gl); D=[(1,0),(1,1),(0,1),(-1,1),(-1,0),(-1,-1),(0,-1),(1,-1)]
    def walk(x,y,k,lanes,col,wd,dd,pad=True):
        P=[(x,y)]; 
        for _ in range(random.randint(2,5)): L=random.randint(3,16)*step; dx,dy=D[k%8]; x+=dx*L; y+=dy*L; P.append((x,y)); k+=random.choice([-1,1])
        for j in range(lanes):
            q=[(a+j*step*.72,b+j*step*.72*(1 if j%1==0 else 0)) for a,b in P]; dd.line(q,fill=col,width=wd,joint='curve')
            if pad:
                for a,b in (q[0],q[-1]): dd.ellipse([a-wd*1.7,b-wd*1.7,a+wd*1.7,b+wd*1.7],fill=col); dd.ellipse([a-wd*.7,b-wd*.7,a+wd*.7,b+wd*.7],fill=(8,8,14))
    for _ in range(n): walk(random.randrange(0,w,step),random.randrange(0,h,step),random.choice([0,2,4,6]),random.choice([1,1,2,4,6]),tuple(int(c*random.uniform(.55,1)) for c in trace),random.choice([3,4,5]),d)
    for _ in range(chips):
        cw,ch=random.choice([(150,150),(210,90),(90,170),(120,120)]); x,y=random.randrange(0,w-cw),random.randrange(0,h-ch)
        for i in range(8,cw-6,16): d.rectangle([x+i,y-12,x+i+7,y+ch+12],fill=(205,190,160))
        d.rectangle([x,y,x+cw,y+ch],fill=(16,16,22)); d.ellipse([x+9,y+9,x+19,y+19],fill=(60,60,70)); d.text((x+14,y+ch//2-12),random.choice(['ICB-7','NX-404','K9-LK','RT-1137','ZERO-D','GH05T']),font=font(24,mono),fill=(150,150,160))
    for _ in range(chips*7): x,y=random.randrange(w),random.randrange(h); a=random.random()<.5; k=random.choice([(140,95,55),(30,30,36),(190,185,175)]); s=(26,13) if a else (13,26); d.rectangle([x-s[0]-5,y-s[1],x+s[0]+5,y+s[1]] if a else [x-s[0],y-s[1]-5,x+s[0],y+s[1]+5],fill=(215,205,185)); d.rectangle([x-s[0]+4,y-s[1],x+s[0]-4,y+s[1]] if a else [x-s[0],y-s[1]+4,x+s[0],y+s[1]-4],fill=k)
    for _ in range(chips*3): d.text((random.randrange(w),random.randrange(h)),random.choice(['R','C','U','J','Q'])+str(random.randrange(10,99)),font=font(17,mono),fill=(185,190,200))
    for _ in range(g_n): walk(random.randrange(0,w,step),random.randrange(0,h,step),random.choice([0,2,4,6]),random.choice([1,1,2,3]),glow,4,gd)
    im.save(O+name+'.png'); gl.save(O+name+'-glow.png')
pcb('pcb',4096,1500,(18,10,44),(150,88,44),400)
# the Corp's glass: precise lines, nothing out of place
W,H=2400,800*1; 
g=Image.new('L',(4096,1400)); d=ImageDraw.Draw(g)
for r in range(-1,30):
    for c in range(-1,52): 
        s=46; x=c*s*1.732+(r%2)*s*.866; y=r*s*1.5; d.line([(x+s*math.sin(k*1.0472),y+s*math.cos(k*1.0472)) for k in range(7)],fill=26,width=2)
        if random.random()<.05: d.polygon([(x+s*.8*math.sin(k*1.0472),y+s*.8*math.cos(k*1.0472)) for k in range(6)],fill=random.choice([14,22,34]))
g.save(O+'hex.png')
e=Image.new('L',(1000,1000)); d=ImageDraw.Draw(e); hx=lambda s,t=0:[(500+s*math.sin(k*1.0472+t),500+s*math.cos(k*1.0472+t)) for k in range(7)]
d.line(hx(455),fill=255,width=10); d.line(hx(425),fill=110,width=4); d.polygon(hx(330)[:6],fill=215); d.polygon(hx(262)[:6],fill=0)
for k in range(3): a=k*2.0944; d.line([(500+80*math.sin(a),500+80*math.cos(a)),(500+425*math.sin(a),500+425*math.cos(a))],fill=0,width=46); d.line([(500,500),(500+225*math.sin(a+1.0472),500+225*math.cos(a+1.0472))],fill=255,width=34)
for k in range(72): a=k*.08727; d.line([(500+(478 if k%6 else 470)*math.sin(a),500+478*math.cos(a)),(500+494*math.sin(a),500+494*math.cos(a))],fill=170,width=4)
e.save(O+'emblem.png')
# painted steel with a hard life: colour, and how much bare metal shows
w,h=4096,1500; n1,n2=noise(w,h,7,6,1),noise(w,h,5,30,2); wear=np.clip((n1*.62+n2*.38-.61)*26,0,1); sc=Image.new('L',(w,h)); d=ImageDraw.Draw(sc)
for _ in range(520): x,y=random.randrange(w),random.randrange(h); a=random.gauss(.3,.5); L=random.expovariate(1/150); d.line([(x,y),(x+L*math.cos(a),y+L*math.sin(a))],fill=random.randrange(60,235),width=random.choice([1,1,1,2,3]))
bare=np.maximum(wear,np.asarray(sc,float)/255); p=np.array([52,58,82])*(.75+.55*n1[...,None]); st=Image.new('L',(w,h)); d=ImageDraw.Draw(st)
for x in range(-300,900,84): d.polygon([(x,h),(x+42,h),(x+42+150,h-150),(x+150,h-150)],fill=255)
m=(np.asarray(st,float)/255)[...,None]*(1-wear[...,None]); hz=np.array([214,176,10]); p=p*(1-m)+hz*m; col=p*(1-bare[...,None])+np.array([128,126,132])*(.7+.5*n2[...,None])*bare[...,None]
Image.fromarray(np.clip(col,0,255).astype('uint8')).save(O+'steel.png'); Image.fromarray((bare*255).astype('uint8')).save(O+'steel-bare.png')
# bench top
w,h=4096,2304; n=noise(w,h,7,3,5); q=noise(w,h,4,60,6); v=(.45+.8*n+.25*(q-.5))[...,None]; Image.fromarray(np.clip(np.array([52,42,58])*v,0,255).astype('uint8')).save(O+'bench.png')
# stickers
def sticker(name,w,h,draw,shape=None):
    S=Image.new('L',(w,h)); d=ImageDraw.Draw(S); (shape or (lambda d:d.rounded_rectangle([14,14,w-14,h-14],40,fill=255)))(d); i=Image.new('RGB',(w,h),(238,236,228)); draw(ImageDraw.Draw(i),i); inner=S.filter(ImageFilter.MinFilter(17)); base=Image.new('RGB',(w,h),(238,236,228)); base.paste(i,(0,0),inner); a=np.asarray(base,float); s=noise(w,h,6,9,len(name)); k=np.clip((s-.70)*30,0,1)[...,None]; a=a*(1-k)+np.array([70,70,80])*k; r=Image.fromarray(a.astype('uint8')).convert('RGBA'); r.putalpha(S); r.save(O+name+'.png')
def t(d,x,y,s,z,c,f=bold): d.text((x,y),s,font=font(z,f),fill=c,anchor='mm')
sticker('s1',900,330,lambda d,i:(d.rectangle([0,0,900,330],fill=(255,18,98)),t(d,450,128,'NO GODS',128,(12,6,30)),t(d,450,232,'NO SYSADMINS',92,(255,240,60))))
def eye(d,i): d.rectangle([0,0,600,600],fill=(10,12,34)); d.polygon([(70,300),(180,190),(300,150),(420,190),(530,300),(420,410),(300,450),(180,410)],fill=(0,226,200)); d.ellipse([185,185,415,415],fill=(10,12,34)); d.ellipse([245,245,355,355],fill=(220,255,40)); [d.line([(300+165*math.cos(a)*1.45,300+165*math.sin(a)*1.25),(300+215*math.cos(a)*1.25,300+215*math.sin(a)*1.2)],fill=(0,226,200),width=12) for a in [k*.5236 for k in range(12)]]
sticker('s2',600,600,eye,lambda d:d.ellipse([14,14,586,586],fill=255))
def bolt(d,i): d.rectangle([0,0,560,640],fill=(214,255,40)); d.polygon([(330,70),(120,360),(265,360),(215,570),(440,265),(295,265)],fill=(14,8,34))
sticker('s3',560,640,bolt)
sticker('s4',900,260,lambda d,i:(d.rectangle([0,0,900,260],fill=(14,12,30)),t(d,450,100,'PROPERTY OF',62,(0,226,200),mono),t(d,450,180,'NOBODY',104,(240,240,235))))
def smile(d,i): d.rectangle([0,0,560,560],fill=(130,50,255)); [d.line([(x-38,190),(x+38,266)],fill=(255,255,255),width=24) or d.line([(x+38,190),(x-38,266)],fill=(255,255,255),width=24) for x in (185,375)]; d.arc([150,230,410,440],20,160,fill=(255,255,255),width=24)
sticker('s5',560,560,smile,lambda d:d.ellipse([14,14,546,546],fill=255))
sticker('s6',760,230,lambda d,i:(d.rectangle([0,0,760,230],fill=(255,170,0)),t(d,380,115,'DO NOT UNPLUG',68,(16,8,20))))
# Anarch: a scorched board run too hot, and steel that someone has been at with spray paint
random.seed(21); np.random.seed(21)
pcb('pcb-anarch',4096,1500,(30,9,5),(196,82,30),330,glow=(255,84,8),g_n=34)
b=np.asarray(Image.open(O+'pcb-anarch.png'),float); burn=np.clip((noise(4096,1500,6,3,31)-.44)*3.2,0,1)[...,None]; Image.fromarray((b*(.30+.70*burn)).astype('uint8')).save(O+'pcb-anarch.png')
w,h=4096,1500; n1=noise(w,h,7,6,1); a=np.array([44,38,38])*(.7+.7*n1[...,None]); bare=np.asarray(Image.open(O+'steel-bare.png'),float)[...,None]/255
def spray(a,colour,mask,soft): m=np.asarray(mask.filter(ImageFilter.GaussianBlur(soft)),float)[...,None]/255; return a*(1-m)+np.array(colour)*m
def blob(points,width): i=Image.new('L',(w,h)); d=ImageDraw.Draw(i); d.line(points,fill=235,width=width,joint='curve'); [d.ellipse([x-width/2,y-width/2,x+width/2,y+width/2],fill=235) for x,y in points]; return i
def drips(i,xs,y0): d=ImageDraw.Draw(i); [(d.line([(x,y0),(x,y0+L)],fill=225,width=9),d.ellipse([x-8,y0+L-8,x+8,y0+L+8],fill=225)) for x in xs for L in [random.randrange(60,190)]]; return i
a=spray(a,(190,40,6),blob([(620,1130),(900,1010),(1180,1120),(1500,1000)],120),16)
a=spray(a,(255,110,16),drips(blob([(1700,1090),(2350,1062),(3050,1100)],60),[1760,1990,2240,2620,2900],1090),7)
a=spray(a,(190,40,6),blob([(3300,1180),(3700,1120)],150),26)
dots=Image.new('L',(w,h)); d=ImageDraw.Draw(dots)
for _ in range(900): x,y=random.gauss(1500,900),random.gauss(1120,130); r=random.expovariate(1/3.2); d.ellipse([x-r,y-r,x+r,y+r],fill=random.randrange(90,240))
a=spray(a,(255,96,12),dots,1); a=a*(1-bare*.8)+np.array([128,120,116])*(.7+.5*n1[...,None])*bare*.8
Image.fromarray(np.clip(a,0,255).astype('uint8')).save(O+'steel-anarch.png')
sticker('a1',1000,330,lambda d,i:(d.rectangle([0,0,1000,330],fill=(16,12,12)),d.rectangle([0,0,1000,70],fill=(255,92,10)),t(d,500,44,'G-MOD RIGHTS NOW',44,(16,12,12),mono),t(d,500,152,'RUN WYLD',150,(255,240,225)),t(d,500,264,'ALL NIGHT. EVERY NIGHT.',58,(255,92,10))))
def paw(d,i): d.rectangle([0,0,560,560],fill=(214,30,12)); d.ellipse([175,265,385,450],fill=(255,236,214)); [d.ellipse([x-46,y-62,x+46,y+62],fill=(255,236,214)) for x,y in((130,250),(225,155),(335,155),(430,250))]
sticker('a2',560,560,paw,lambda d:d.ellipse([14,14,546,546],fill=255))
sticker('a3',760,230,lambda d,i:(d.rectangle([0,0,760,230],fill=(255,236,214)),t(d,380,82,'IF FOUND',58,(16,12,12),mono),t(d,380,156,'SET ON FIRE',84,(214,30,12))))
# Weyland: launch rails that all lead to its mark, over a surveyor's grid
random.seed(34); W,H=4096,1400; CX,CY=int(W*.434),H//2; g=Image.new('L',(W,H)); d=ImageDraw.Draw(g)
for x in range(0,W,64): d.line([(x,0),(x,H)],fill=16 if x%256 else 34,width=2)
for y in range(CY%64,H,64): d.line([(0,y),(W,y)],fill=16 if (y-CY)%256 else 34,width=2)
for x in range(128,W,256):
    for y in range(CY%256,H,256): d.line([(x-9,y),(x+9,y)],fill=70,width=2); d.line([(x,y-9),(x,y+9)],fill=70,width=2)
for ex,ey in ((-60,120),(-60,980),(700,H+60),(2500,H+60),(W+60,1180),(W+60,300),(2700,-60),(760,-60)):
    L=math.hypot(ex-CX,ey-CY); ux,uy=(ex-CX)/L,(ey-CY)/L
    for k in range(-5,6): s0,s1=k*3.0,k*13.0; d.line([(CX+ux*560-uy*s0,CY+uy*560+ux*s0),(ex-uy*s1,ey+ux*s1)],fill=96 if abs(k)==5 else random.choice([20,34,52]),width=5 if abs(k)==5 else 3)
    for _ in range(9): q=random.uniform(.32,1); k=random.choice([-3,-1,1,3]); f=lambda q:(CX+ux*L*q-uy*k*(3+10*q),CY+uy*L*q+ux*k*(3+10*q)); d.line([f(q),f(q+random.uniform(.02,.07))],fill=200,width=6)
    for q in (.45,.6,.75,.9): m=72*q; x,y=CX+ux*L*q,CY+uy*L*q; d.line([(x-uy*m*1.25,y+ux*m*1.25),(x+uy*m*1.25,y-ux*m*1.25)],fill=64,width=6)
g.save(O+'rails.png')
mark=lambda name: Image.open(f'symbols/{name}.png').convert('RGBA')
e=Image.new('L',(1000,1000)); d=ImageDraw.Draw(e); d.ellipse([28,28,972,972],outline=150,width=5); d.ellipse([52,52,948,948],outline=70,width=3)
for k in range(120): a_=k*math.tau/120; r=462 if k%10 else 440; d.line([(500+r*math.sin(a_),500+r*math.cos(a_)),(500+472*math.sin(a_),500+472*math.cos(a_))],fill=150,width=4)
e=Image.merge('RGB',(e.point(lambda v:v*60//255),e,e.point(lambda v:v*150//255))); i=mark('weyland').resize((640,640),Image.LANCZOS); e.paste(i,(180,170),i); e.save(O+'emblem-weyland.png')
i=mark('anarch').getchannel('A').resize((900,900),Image.LANCZOS); m=Image.new('L',(1000,1000)); m.paste(i,(50,50)); st=Image.new('RGBA',(1000,1000),(232,74,10,255)); st.putalpha(m); st.save(O+'stencil-anarch.png')
print(bold,mono)
