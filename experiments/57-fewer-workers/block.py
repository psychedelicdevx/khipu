import subprocess,socket,threading,time,sqlite3,os,sys
HERE=os.path.dirname(os.path.abspath(__file__)); KHIPU=os.path.abspath(sys.argv[1]); os.chdir(sys.argv[2]); HOLD=6
PROGRAM=os.path.join(HERE,"block.kp")
if not os.path.exists("pipe"): os.mkfifo("pipe")
def serve(s):
    def one(c):
        time.sleep(HOLD)
        try: c.sendall(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"); c.close()
        except OSError: pass
    while True:
        try: c,_=s.accept()
        except OSError: return
        threading.Thread(target=one,args=(c,),daemon=True).start()
s=socket.socket(); s.bind(("127.0.0.1",0)); s.listen(); port=str(s.getsockname()[1]); threading.Thread(target=serve,args=(s,),daemon=True).start()
db=sqlite3.connect("busy.db",isolation_level=None,check_same_thread=False); db.execute("create table if not exists t(a)")
for kind in ("none","pipe","input","http","redis","postgres","sqlite"):
    if kind=="sqlite": db.execute("begin immediate")
    q=subprocess.Popen([KHIPU,PROGRAM,kind,port],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
    def free():
        if kind=="pipe":
            try: os.close(os.open("pipe",os.O_WRONLY|os.O_NONBLOCK))
            except OSError as e: print("pipe",e)
        if kind=="sqlite": db.execute("rollback")
        if kind=="input": q.stdin.write("x\n"); q.stdin.flush()
    t=threading.Timer(HOLD,free); t.start()
    try: out=q.stdout.read(); q.wait(20)
    finally: q.kill()
    t.join(); lines=out.split("\n")
    print(kind,"|"," ".join(l.replace("loop ","") for l in lines if l.startswith(("small","loop"))),"|",[l[:110] for l in lines if l and not l.startswith(("small","loop"))][:2],flush=True)
