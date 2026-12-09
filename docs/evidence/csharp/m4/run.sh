#!/bin/bash
source /tmp/dn-env.sh
D=/tmp/dotnet/dotnet
cd /tmp/csharp-proofs/m4/App
rm -rf target bin obj
f() { grep -E 'error|Error\(s\)|Warning\(s\)|Build succeeded|FAILED' "$1" | sed 's#/private/tmp/csharp-proofs/m4/App/##g' | sort -u; }
echo "== 1 baseline"; $D build > b1.log 2>&1; echo exit=$?; f b1.log
W=target/mutation-workers/run-1/worker-0
mkdir -p $W && cp *.cs $W/
echo "== 2 .cs copy under $W"; $D build > b2.log 2>&1; echo exit=$?; f b2.log
mkdir -p target/.csharp && mv target/mutation-workers target/.csharp/
W=target/.csharp/mutation-workers/run-1/worker-0
echo "== 3 same copy moved to $W"; $D build > b3.log 2>&1; echo exit=$?; f b3.log
cp App.csproj $W/
echo "== 4 worker also holds App.csproj; build inside worker"; (cd $W && $D build > ../../../../../b4w.log 2>&1; echo exit=$?); f b4w.log; ls -a $W
echo "== 4b root build with built worker under dot path"; $D build > b4.log 2>&1; echo exit=$?; f b4.log
mv target/.csharp/mutation-workers target/
echo "== 5 same built worker at target/mutation-workers"; $D build > b5.log 2>&1; echo exit=$?; f b5.log
rm -rf target
