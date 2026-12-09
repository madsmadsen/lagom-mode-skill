#!/bin/bash
# usage: cases.sh <dir> ; reads lines "name|signature|body-expression" from stdin
source /tmp/dn-env.sh
D=/tmp/dotnet/dotnet
B=/tmp/csharp-proofs/p2/$1; mkdir -p $B; cd $B
while IFS='|' read -r n sig e; do
  [ -z "$n" ] && continue
  rm -rf $n; mkdir -p $n
  printf '<Project Sdk="Microsoft.NET.Sdk">\n  <PropertyGroup><TargetFramework>net9.0</TargetFramework><Nullable>enable</Nullable></PropertyGroup>\n</Project>\n' > $n/$n.csproj
  printf 'namespace P;\npublic static class C\n{\n    public static %s\n    {\n        %s\n    }\n}\n' "$sig" "$e" > $n/C.cs
  $D build $n/$n.csproj > $n.log 2>&1; ec=$?
  echo "== $n: exit=$ec   | $(sed -n 6p $n/C.cs | sed 's/^ *//')"
  grep -E '(error|warning) [A-Z]+[0-9]+' $n.log | sed -E 's#^.*/C\.cs#  C.cs#; s# \[.*\]$##' | sort -u
  if grep -qE 'warning [A-Z]+[0-9]+' $n.log; then
    $D build $n/$n.csproj --no-incremental -p:TreatWarningsAsErrors=true > $n.twae.log 2>&1; echo "   (TWAE) exit=$?"
  fi
done
