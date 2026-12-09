#!/bin/bash
source /tmp/dn-env.sh
set -x
cd /tmp/csharp-proofs/r4/i3/b; rm -rf Tmssdk
dotnet new mstest --sdk -n Tmssdk -o Tmssdk; echo "new mstest --sdk exit=$?"
cat Tmssdk/Tmssdk.csproj; ls Tmssdk
grep -c 'Microsoft.NET.Test.Sdk' Tmssdk/Tmssdk.csproj
grep -c 'coverlet' Tmssdk/Tmssdk.csproj
cd Tmssdk; dotnet test > test.log 2>&1; echo "mstest --sdk dotnet test exit=$?"; tail -15 test.log
grep -o '"Microsoft.NET.Test.Sdk/[0-9.]*"' obj/project.assets.json | sort -u
