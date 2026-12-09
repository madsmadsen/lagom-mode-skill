#!/bin/bash
source /tmp/dn-env.sh
D=/tmp/dotnet/dotnet
B=/tmp/csharp-proofs/p2/sw
mk() { # name: clean clone of the committed m6/cpm layout (CPM, test project without coverlet)
  R=$B/$1; rm -rf $R; mkdir -p $B; git clone -q /tmp/csharp-proofs/m6/cpm $R; cd $R
  git config user.email p@x; git config user.name p
  printf '.local/\n*.log\n' >> .gitignore; git commit -qam 'ignore sandbox artifacts'
}
steps() {
  echo '$ dotnet add src/Lib.Tests/Lib.Tests.csproj package coverlet.collector'
  $D add src/Lib.Tests/Lib.Tests.csproj package coverlet.collector > add.log 2>&1; echo exit=$?
  grep -E 'error|warn|added to' add.log | sed 's#/private/tmp/csharp-proofs/p2/sw/##g'
  echo '$ git status --short'; git status --short
  echo '$ dotnet restore src/S.sln'
  $D restore src/S.sln > restore.log 2>&1; echo exit=$?
  grep -E 'error|warn' restore.log | sed 's#/private/tmp/csharp-proofs/p2/sw/##g'
  echo "coverlet in src/Lib.Tests/obj/project.assets.json: $(grep -c coverlet src/Lib.Tests/obj/project.assets.json)"
  echo '$ git checkout -- .'; git checkout -- .
  echo '$ git status --short'; git status --short; echo '(end status)'
  echo '$ dotnet test src/S.sln --no-restore --collect "XPlat Code Coverage" -- DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov'
  $D test src/S.sln --no-restore --collect "XPlat Code Coverage" -- DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov > test.log 2>&1; echo exit=$?
  grep -iE 'error|warn|Could not find|Passed!|Failed!|coverage\.info' test.log | sed 's#/private/tmp/csharp-proofs/p2/sw/##g; s#/tmp/csharp-proofs/p2/sw/##g' | sort -u
  echo '$ find . -name coverage.info'; find . -name coverage.info; echo '(end find)'
  for f in $(find . -name coverage.info); do grep -E '^SF:|^DA:' $f; done
  echo '$ git status --short'; git status --short; echo '(end status)'
}
echo "################ item 2: CPM, fresh clone (no bin/obj)"
mk i2; steps
echo
echo "################ item 3a: CPM, dotnet build first, then the same steps"
mk i3a
echo '$ dotnet build src/S.sln'; $D build src/S.sln > build.log 2>&1; echo exit=$?; grep -E 'Build succeeded|error' build.log
steps
echo
echo "################ item 3b: CPM + RestorePackagesWithLockFile=true, committed packages.lock.json"
mk i3b
sed -i '' 's#<IsPackable>false</IsPackable>#<IsPackable>false</IsPackable>\n    <RestorePackagesWithLockFile>true</RestorePackagesWithLockFile>#' src/Lib.Tests/Lib.Tests.csproj
grep -n RestorePackagesWithLockFile src/Lib.Tests/Lib.Tests.csproj
$D restore src/S.sln > prerestore.log 2>&1; echo "pre-restore exit=$?"
git add -A; git commit -qm 'lock file'; echo '$ git ls-files | grep lock'; git ls-files | grep lock
echo "coverlet in committed lock: $(grep -c coverlet src/Lib.Tests/packages.lock.json)"
rm -rf src/*/obj src/*/bin
steps
echo "coverlet in lock after test: $(grep -c coverlet src/Lib.Tests/packages.lock.json)"
echo
echo "################ item 3c: as 3b, plus RestoreLockedMode=true (CI setting)"
mk i3c
sed -i '' 's#<IsPackable>false</IsPackable>#<IsPackable>false</IsPackable>\n    <RestorePackagesWithLockFile>true</RestorePackagesWithLockFile>\n    <RestoreLockedMode>true</RestoreLockedMode>#' src/Lib.Tests/Lib.Tests.csproj
$D restore src/S.sln -p:RestoreLockedMode=false > prerestore.log 2>&1; echo "pre-restore exit=$?"
git add -A; git commit -qm 'lock file'; rm -rf src/*/obj src/*/bin
steps
