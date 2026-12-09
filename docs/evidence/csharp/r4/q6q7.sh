#!/bin/bash
source /tmp/dn-env.sh
L=/tmp/csharp-proofs/r4
{
set -x
cd /tmp/csharp-proofs/d5/sol; rm -rf $L/q6
dotnet restore Sol.sln; echo "restore exit=$?"
dotnet test Sol.sln --no-restore --collect "XPlat Code Coverage" --results-directory /tmp/csharp-proofs/r4/q6/raw -- DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov; echo "test exit=$?"
find /tmp/csharp-proofs/r4/q6/raw -name coverage.info
} > $L/q6.log 2>&1
{
set -x
rm -rf $L/q7none; mkdir -p $L/q7none; cd $L/q7none; ls -A
dotnet test; ec=$?; echo "none: exit=$ec"
} > $L/q7-none.log 2>&1
