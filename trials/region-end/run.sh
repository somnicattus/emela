# Builds every program natively in three modes and with AddressSanitizer, and
# runs it with the leak check. $1: the compiler, $2: this directory, $3...: names.
E=$1; S=$2; shift 2
R=$(mktemp -d)
one() {
  d=$R/$1-$2; mkdir -p $d; cp $S/$1.emel $d/; cd $d
  case $2 in asan) export EMELA_CC_ARGS="-fsanitize=address -g -O1" ASAN_OPTIONS=detect_leaks=0;; *) export EMELA_TRIAL_REGION=$2;; esac
  if ! timeout 200 $E build --experimental-dyn-handler --target native $1.emel >build.txt 2>&1; then echo "$1 $2 BUILD: $(grep -m2 -E 'error|Error' build.txt | tr '\n' ' ')"; return; fi
  EMELA_LEAK_CHECK=1 timeout 60 ./target/emela/native/main >out.txt 2>err.txt; code=$?
  echo "$1 $2 exit $code | $(cat out.txt err.txt | tr '\n' ' ' | cut -c1-230)"
}
i=0
for n in "$@"; do for v in off refs types asan; do one $n $v & i=$((i+1)); [ $((i%6)) = 0 ] && wait; done; done; wait
rm -rf $R
