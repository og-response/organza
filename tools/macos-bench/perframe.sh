#!/bin/zsh
# run.sh <binary> <tag> <scene>...: headless Metal run, main-thread mallocs per second
b=$1; t=$2; shift 2
for s in $@; do
  PERFRAME_OUT=$PWD/$t-$s.txt DYLD_INSERT_LIBRARIES=$PWD/libperframe.dylib $b --headless --metal --auto --only $s --frames 1800 >$PWD/$t-$s.out 2>&1 </dev/null
  echo "== $t $s: $(python3 -I -c "
import sys,statistics
a=[int(x) for x in open('$PWD/$t-$s.txt') if x.strip()][1:]
v=[x for x in a if x>0][2:-1]
print('per frame (60 Hz), seconds 5..end: median %.1f  mean %.1f  n=%d'%(statistics.median(v)/60,sum(v)/len(v)/60,len(v)))")"
done
