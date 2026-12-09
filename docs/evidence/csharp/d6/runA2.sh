#!/bin/bash
source /tmp/dn-env.sh
D=/tmp/dotnet/dotnet
COV=(test --collect:"XPlat Code Coverage" -- DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov)
mk() {
  R=/tmp/csharp-proofs/d6/$1; rm -rf $R; mkdir -p $R/Lib $R/Lib.Tests; cd $R
  git init -q . && git config user.email p@x && git config user.name p
  printf 'bin/\nobj/\nTestResults/\n.local/\n*.log\n' > .gitignore
  cat > Lib/Lib.csproj <<X
<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup><TargetFramework>net9.0</TargetFramework></PropertyGroup>
</Project>
X
  printf 'namespace Lib;\npublic static class M { public static int Twice(int x) => x * 2; }\n' > Lib/M.cs
  cat > Lib.Tests/Lib.Tests.csproj <<X
<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <TargetFramework>net9.0</TargetFramework>
    <IsPackable>false</IsPackable>
  </PropertyGroup>
  <ItemGroup>
    <PackageReference Include="Microsoft.NET.Test.Sdk" Version="17.12.0" />
    <PackageReference Include="xunit" Version="2.9.2" />
    <PackageReference Include="xunit.runner.visualstudio" Version="2.8.2" />
  </ItemGroup>
  <ItemGroup><ProjectReference Include="../Lib/Lib.csproj" /></ItemGroup>
</Project>
X
  printf 'using Xunit;\nnamespace Lib.Tests;\npublic class MTests { [Fact] public void T() => Assert.Equal(4, Lib.M.Twice(2)); }\n' > Lib.Tests/MTests.cs
  $D new sln -n S >/dev/null && $D sln add Lib/Lib.csproj Lib.Tests/Lib.Tests.csproj >/dev/null
  git add -A && git commit -qm init
}
show() {
  echo "exit=$1"
  grep -iE 'data ?collector|coverlet|Could not find|Passed!|Failed!|coverage\.info|Attachments|warning|error' test.log | sed 's#/private/tmp/csharp-proofs/d6/##g' | sort -u
  echo "\$ find . -name 'coverage.*'"; find . -name 'coverage.*' | grep -v '/obj/' ; echo "(end find)"
  echo "\$ git status --short"; git status --short; echo "(end status)"
}
echo "######## A2 (fixed setup): add package, dotnet restore with csproj changed, git checkout csproj, dotnet test --no-restore"
mk vA2; $D add Lib.Tests/Lib.Tests.csproj package coverlet.collector > add.log 2>&1; echo add-exit=$?
$D restore S.sln > restore.log 2>&1; echo restore-exit=$?
git checkout -- Lib.Tests/Lib.Tests.csproj; echo "after checkout:"; git status --short
$D test --no-restore --collect:"XPlat Code Coverage" -- DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov > test.log 2>&1; show $?
