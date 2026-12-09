#!/bin/bash
source /tmp/dn-env.sh
D=/tmp/dotnet/dotnet
cd /tmp/csharp-proofs
echo "### item 4: d7/bmut  (C.cs line 6: $(sed -n 6p d7/bmut/C.cs | sed 's/^ *//'))"
echo '$ dotnet build d7/bmut/bmut.csproj --no-incremental -p:TreatWarningsAsErrors=true'
$D build d7/bmut/bmut.csproj --no-incremental -p:TreatWarningsAsErrors=true > p2/i4.log 2>&1; echo exit=$?
grep -E '(error|warning) [A-Z]+[0-9]+|Build succeeded|Build FAILED|Error\(s\)|Warning\(s\)' p2/i4.log | sed -E 's#^.*/C\.cs#C.cs#; s# \[.*\]$##' | sort -u
echo '(control) $ dotnet build d7/bmut/bmut.csproj --no-incremental'
$D build d7/bmut/bmut.csproj --no-incremental > p2/i4c.log 2>&1; echo exit=$?
grep -E '(error|warning) [A-Z]+[0-9]+' p2/i4c.log | sed -E 's#^.*/C\.cs#C.cs#; s# \[.*\]$##' | sort -u
echo "### item 5: m5/mut3 (csproj has <TreatWarningsAsErrors>true</TreatWarningsAsErrors>; C.cs: $(sed -n 4p m5/mut3/C.cs | sed 's/^ *//'))"
grep -n TreatWarnings m5/mut3/mut3.csproj
echo '(control) $ dotnet build m5/mut3/mut3.csproj --no-incremental'
$D build m5/mut3/mut3.csproj --no-incremental > p2/i5c.log 2>&1; echo exit=$?
grep -E '(error|warning) [A-Z]+[0-9]+' p2/i5c.log | sed -E 's#^.*/C\.cs#C.cs#; s# \[.*\]$##' | sort -u
echo '$ dotnet build m5/mut3/mut3.csproj --no-incremental -p:TreatWarningsAsErrors=false'
$D build m5/mut3/mut3.csproj --no-incremental -p:TreatWarningsAsErrors=false > p2/i5.log 2>&1; echo exit=$?
grep -E '(error|warning) [A-Z]+[0-9]+|Build succeeded|Build FAILED' p2/i5.log | sed -E 's#^.*/C\.cs#C.cs#; s# \[.*\]$##' | sort -u
