import sys,socket,subprocess,struct,threading,time,os
import sys
try: os.unlink('/tmp/rune-x/net')
except OSError: pass
p=subprocess.Popen(["passt","--foreground","--socket","/tmp/rune-x/net","--tcp-ports","8443","--udp-ports","none"])
time.sleep(1)
s=socket.socket(socket.AF_UNIX);s.connect('/tmp/rune-x/net')
u=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);u.connect(("192.0.2.1",9));me=u.getsockname()[0];print("me",me)
def rd():
    b=b''
    while 1:
        b+=s.recv(65536)
        while len(b)>=4:
            n=struct.unpack('>I',b[:4])[0]
            if len(b)<4+n:break
            f=b[4:4+n];b=b[4+n:]
            t=f[12:14].hex()
            if t=='0800':print(round(time.time()-t0,1),f[:6].hex(':'),'ip proto',f[23],socket.inet_ntoa(f[26:30]),'->',socket.inet_ntoa(f[30:34]),f[34:38].hex(),'flags',hex(f[47]) if f[23]==6 else '',flush=True)
            else:print(t,f[:6].hex(':'),f[14:].hex()[:60],flush=True)
t0=time.time()
threading.Thread(target=rd,daemon=True).start()
time.sleep(1)
c=socket.socket();c.settimeout(13)
try:
    c.connect((me,8443));print('connected');print(c.recv(10))
except OSError as e:print(round(time.time()-t0,1),e)
p.terminate()
