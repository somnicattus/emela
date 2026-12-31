# Compares three ways of holding a handler, natively: the baseline compiler, the trial compiler with
# closures (EMELA_TRIAL_HANDLER=closures) and with handler records. Runs each program in a random
# order, the records twice under two names to show the noise; prints the median time and peak memory.
# $1: the baseline compiler, $2: the trial compiler, $3: rounds, $4...: files.
B=$1; E=$2; N=$3; shift 3
R=$(mktemp -d)
build() { d=$R/$(basename $1 .emel)-$2; mkdir -p $d; cp $1 $d/; cd $d; c=$E; [ $2 = base ] && c=$B
  EMELA_TRIAL_HANDLER=$2 $c build --experimental-dyn-handler --target native $(basename $1) >build.txt 2>&1 || { echo "$1 $2 BUILD"; head -5 build.txt; }; }
for f in "$@"; do for v in base closures records; do build $f $v & done; wait; done
python3 - $R $N "$@" <<'PY'
import os,sys,time,random,statistics as st
R,N=sys.argv[1],int(sys.argv[2]); V=["base","closures","records","records2"]
for f in sys.argv[3:]:
    n=os.path.basename(f)[:-5]; ts={v:[] for v in V}; mem={}
    for _ in range(N):
        for v in random.sample(V,4):
            exe=f"{R}/{n}-{v.rstrip('2')}/target/emela/native/main"
            if not os.path.exists(exe): continue
            t=time.perf_counter(); pid=os.fork()
            if pid==0:
                fd=os.open("/dev/null",os.O_WRONLY); os.dup2(fd,1); os.dup2(fd,2); os.execv(exe,[exe])
            _,s,ru=os.wait4(pid,0); ts[v].append(time.perf_counter()-t); mem[v]=ru.ru_maxrss
            if s: print(n,v,"status",s)
    print(f"{n:24}"," | ".join(f"{v} {st.median(x)*1000:.0f}ms (min {min(x)*1000:.0f}) {mem[v]/1024:.0f}MiB" for v,x in ts.items() if x),flush=True)
PY
rm -rf $R
