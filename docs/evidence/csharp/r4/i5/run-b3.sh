#!/bin/bash
# B with two workers at once: worker-0 holds the mutant, worker-1 the original bytes. Both link root bin/ obj/.
source /tmp/dn-env.sh
D=/tmp/dotnet/dotnet
L=/tmp/csharp-proofs/r4/i5; R=$L/rootB; W0=$R/target/.csharp/mutation-workers/run-1/worker-0; W1=$R/target/.csharp/mutation-workers/run-1/worker-1
rm -rf $W1; cp -R $W0 $W1; rm -rf $W1/Tests/bin/* $W1/Tests/obj/*
sed 's/        return 0;/        return 1;/' $R/Calc.cs > $W0/Calc.cs; cp $R/Calc.cs $W1/Calc.cs
for i in 1 2 3 4; do
  (cd $W0 && $D test Sol.sln > $L/B3-w0-$i.log 2>&1; echo "round $i worker-0 (mutant)   exit=$?") &
  (cd $W1 && $D test Sol.sln > $L/B3-w1-$i.log 2>&1; echo "round $i worker-1 (original) exit=$?") &
  wait
  for w in w0 w1; do grep -hE 'Passed!|Failed!|error' $L/B3-$w-$i.log | sed "s#$R#<root>#g" | sort -u | head -3 | sed "s/^/   $w: /"; done
done
