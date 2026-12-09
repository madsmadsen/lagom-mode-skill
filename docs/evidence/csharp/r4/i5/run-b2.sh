#!/bin/bash
# B follow-up: does the mutant worker run leave the mutant in the ROOT build output?
source /tmp/dn-env.sh
D=/tmp/dotnet/dotnet
L=/tmp/csharp-proofs/r4/i5; R=$L/rootB; W=$R/target/.csharp/mutation-workers/run-1/worker-0
sed 's/        return 0;/        return 1;/' $R/Calc.cs > $W/Calc.cs
echo '$ worker: dotnet test Sol.sln (mutant)'
(cd $W && $D test Sol.sln > $L/B2-test.log 2>&1; echo exit=$?); grep -E 'Passed!|Failed!' $L/B2-test.log
echo '$ root: dotnet build Sol.sln (root Calc.cs is the original)'
(cd $R && $D build Sol.sln > $L/B2-rootbuild.log 2>&1; echo exit=$?); grep -E 'Build succeeded|Error\(s\)' $L/B2-rootbuild.log
grep -c 'CoreCompile' $L/B2-rootbuild.log
echo '$ root: dotnet test Sol.sln --no-build'
(cd $R && $D test Sol.sln --no-build > $L/B2-roottest.log 2>&1; echo exit=$?); grep -E 'Passed!|Failed!|\[FAIL\]' $L/B2-roottest.log
echo '$ root: dotnet test Sol.sln (with build)'
(cd $R && $D test Sol.sln > $L/B2-roottest2.log 2>&1; echo exit=$?); grep -E 'Passed!|Failed!|\[FAIL\]' $L/B2-roottest2.log
