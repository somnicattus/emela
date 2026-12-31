# Builds each program with the baseline compiler and the trial compiler (three
# modes), then runs them in turn 9 times and prints the median time and the peak memory.
# $1: the baseline compiler, $2: the trial compiler, $3: this directory, $4...: names.
B=$1; E=$2; S=$3; shift 3
R=$(mktemp -d)
build() { d=$R/$1-$2; mkdir -p $d; cp -r $S/$1.emel $d/; cd $d; c=$E; [ $2 = base ] && c=$B
  EMELA_TRIAL_REGION=$2 $c build --experimental-dyn-handler --target native $1.emel >build.txt 2>&1 || { echo "$1 $2 BUILD"; head -12 build.txt; }; }
for n in "$@"; do for v in base off refs types; do build $n $v & done; wait; done
python3 - $R "$@" <<'PY'
import os,sys,time,statistics as st
R=sys.argv[1]; V=["base","off","refs","types"]
for n in sys.argv[2:]:
    ts={v:[] for v in V}; mem={}
    for _ in range(9):
        for v in V:
            exe=f"{R}/{n}-{v}/target/emela/native/main"
            if not os.path.exists(exe): continue
            t=time.perf_counter(); pid=os.fork()
            if pid==0:
                fd=os.open("/dev/null",os.O_WRONLY); os.dup2(fd,1); os.dup2(fd,2); os.execv(exe,[exe])
            _,s,ru=os.wait4(pid,0); ts[v].append(time.perf_counter()-t); mem[v]=ru.ru_maxrss
            if s: print(n,v,"status",s)
    print(n," ".join(f"{v}: {st.median(x)*1000:.0f}ms (min {min(x)*1000:.0f}) {mem[v]/1024:.1f}MiB |" for v,x in ts.items() if x))
PY
rm -rf $R
