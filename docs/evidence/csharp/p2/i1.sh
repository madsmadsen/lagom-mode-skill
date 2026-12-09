#!/bin/bash
source /tmp/dn-env.sh
D=/tmp/dotnet/dotnet
cd /tmp/csharp-proofs/d5/sol
rm -rf /tmp/csharp-proofs/r1
echo '$ dotnet test --collect "XPlat Code Coverage" --results-directory /tmp/csharp-proofs/r1/raw -- DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov'
$D test --collect "XPlat Code Coverage" --results-directory /tmp/csharp-proofs/r1/raw -- DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov > /tmp/csharp-proofs/p2/i1-test.log 2>&1; echo exit=$?
grep -E 'Passed!|Failed!|coverage\.info|Attachments' /tmp/csharp-proofs/p2/i1-test.log
echo '$ find /tmp/csharp-proofs/r1/raw -name coverage.info'
find /tmp/csharp-proofs/r1/raw -name coverage.info
echo "files: $(find /tmp/csharp-proofs/r1/raw -name coverage.info | wc -l)"
echo "GUID folders: $(find /tmp/csharp-proofs/r1/raw -mindepth 1 -maxdepth 1 -type d | wc -l)"
echo '$ find /tmp/csharp-proofs/r1/raw (all)'; find /tmp/csharp-proofs/r1/raw
for f in $(find /tmp/csharp-proofs/r1/raw -name coverage.info); do echo "== $f"; grep -E '^SF:|^DA:(7|10|13|15),' $f; done
echo '$ find . -path "*TestResults*" -newer /tmp/csharp-proofs/p2/i1.sh -name coverage.info  (new files under project folders?)'
find . -name coverage.info -newer /tmp/csharp-proofs/p2/i1.sh
