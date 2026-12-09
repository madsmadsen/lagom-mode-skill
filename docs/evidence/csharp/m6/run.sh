#!/bin/bash
source /tmp/dn-env.sh
D=/tmp/dotnet/dotnet
mkrepo() { # dir cpm(1/0)
  R=/tmp/csharp-proofs/m6/$1; rm -rf $R; mkdir -p $R/src/Lib $R/src/Lib.Tests; cd $R
  git init -q . && git config user.email p@x && git config user.name p
  printf 'bin/\nobj/\nTestResults/\n' > .gitignore
  cat > Directory.Build.props <<X
<Project>
  <PropertyGroup>
    <LangVersion>latest</LangVersion>
  </PropertyGroup>
</Project>
X
  if [ $2 = 1 ]; then
  cat > Directory.Packages.props <<X
<Project>
  <PropertyGroup>
    <ManagePackageVersionsCentrally>true</ManagePackageVersionsCentrally>
  </PropertyGroup>
  <ItemGroup>
    <PackageVersion Include="Microsoft.NET.Test.Sdk" Version="17.12.0" />
    <PackageVersion Include="xunit" Version="2.9.2" />
    <PackageVersion Include="xunit.runner.visualstudio" Version="2.8.2" />
  </ItemGroup>
</Project>
X
  V=""; else V=' Version="X"'; fi
  cat > src/Lib/Lib.csproj <<X
<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup><TargetFramework>net9.0</TargetFramework></PropertyGroup>
</Project>
X
  printf 'namespace Lib;\npublic static class M { public static int Twice(int x) => x * 2; }\n' > src/Lib/M.cs
  t() { [ $2 = 1 ] && echo "" || echo " Version=\"$1\""; }
  cat > src/Lib.Tests/Lib.Tests.csproj <<X
<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <TargetFramework>net9.0</TargetFramework>
    <IsPackable>false</IsPackable>
  </PropertyGroup>
  <ItemGroup>
    <PackageReference Include="Microsoft.NET.Test.Sdk"$(t 17.12.0 $2) />
    <PackageReference Include="xunit"$(t 2.9.2 $2) />
    <PackageReference Include="xunit.runner.visualstudio"$(t 2.8.2 $2) />
  </ItemGroup>
  <ItemGroup>
    <ProjectReference Include="../Lib/Lib.csproj" />
  </ItemGroup>
</Project>
X
  printf 'using Xunit;\nnamespace Lib.Tests;\npublic class MTests { [Fact] public void T() => Assert.Equal(4, Lib.M.Twice(2)); }\n' > src/Lib.Tests/MTests.cs
  (cd src && $D new sln -n S >/dev/null && $D sln add Lib/Lib.csproj Lib.Tests/Lib.Tests.csproj >/dev/null)
  git add -A && git commit -qm init
  echo "### layout ($1)"; git ls-files
  echo "### dotnet add src/Lib.Tests/Lib.Tests.csproj package coverlet.collector"
  $D add src/Lib.Tests/Lib.Tests.csproj package coverlet.collector > add.log 2>&1; echo exit=$?
  grep -E 'info : (Adding|PackageReference|Package .* is compatible|Writing)|error|warn' add.log | sed 's#/private/tmp/csharp-proofs/m6/##g'
  echo "### git status --short"; git status --short
  echo "### git diff"; git diff
}
mkrepo cpm 1
mkrepo nocpm 0
