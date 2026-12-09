#!/bin/bash
source /tmp/dn-env.sh
D=/tmp/dotnet/dotnet
S=$(realpath /tmp/csharp-proofs/p2)/sol11; rm -rf $S; cp -R /tmp/csharp-proofs/d5/sol $S
find $S -type d \( -name bin -o -name obj -o -name TestResults \) -prune -exec rm -rf {} +
W=$S/target/.csharp/mutation-workers/run-1/worker-0
cat > $S/Directory.Build.targets <<'T'
<Project>
  <Target Name="RequireProofProp" BeforeTargets="Build" Condition="'$(ProofProp)' != 'yes'">
    <Error Text="ProofProp missing (root Directory.Build.targets at $(MSBuildThisFileDirectory))" />
  </Target>
</Project>
T
echo "worker (MU-44 layout from item 8, copied with sol): $(ls -A $W | tr '\n' ' ')"
echo '$ cat Directory.Build.targets (root only)'; cat $S/Directory.Build.targets
b() { (cd $1 && $D build Sol.sln $2 > $3 2>&1; echo "exit=$?"); grep -E 'error|Build succeeded' $3 | sed -E "s#$S#<root>#g; s#^ +##; s# \[.*\]\$##" | sort -u; }
echo '== 1 root: dotnet build Sol.sln'; b $S "" $S/../i11-1.log
echo '== 2 root: dotnet build Sol.sln -p:ProofProp=yes'; b $S "-p:ProofProp=yes" $S/../i11-2.log
echo '== 3 worker (no Directory.Build.targets in the worker): dotnet build Sol.sln'; b $W "" $S/../i11-3.log
echo '== 4 worker: dotnet build Sol.sln -p:ProofProp=yes'; b $W "-p:ProofProp=yes" $S/../i11-4.log
sed 's/root Directory.Build.targets/worker copy of Directory.Build.targets/' $S/Directory.Build.targets > $W/Directory.Build.targets
echo '== 5 worker holds its own copy (MU-44 item 2): dotnet build Sol.sln'; b $W "" $S/../i11-5.log
