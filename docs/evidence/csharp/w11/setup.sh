#!/bin/bash
source /tmp/dn-env.sh
D=/tmp/dotnet/dotnet
B=/tmp/csharp-proofs/w11; R=$B/root
rm -rf $R $B/helper; mkdir -p $R/Lib $R/Lib.Tests $R/Tools $R/localfeed $B/helper
# a package that exists only in the local feed
cat > $B/helper/ProofHelper.csproj <<X
<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup><TargetFramework>net9.0</TargetFramework><PackageId>ProofHelper</PackageId><Version>1.0.0</Version></PropertyGroup>
</Project>
X
printf 'namespace ProofHelper;\npublic static class H { public static int One() => 1; }\n' > $B/helper/H.cs
$D pack $B/helper -o $R/localfeed > $B/pack.log 2>&1; echo pack-exit=$?
cd $R
cat > global.json <<X
{
  "sdk": { "version": "9.0.321", "rollForward": "latestFeature" },
  "msbuild-sdks": { "Microsoft.Build.NoTargets": "3.7.56" }
}
X
cat > nuget.config <<X
<?xml version="1.0" encoding="utf-8"?>
<configuration>
  <packageSources>
    <clear />
    <add key="nuget.org" value="https://api.nuget.org/v3/index.json" />
    <add key="local" value="localfeed" />
  </packageSources>
</configuration>
X
cat > Directory.Build.props <<X
<Project>
  <PropertyGroup>
    <TargetFramework>net9.0</TargetFramework>
    <ImplicitUsings>enable</ImplicitUsings>
  </PropertyGroup>
</Project>
X
cat > Directory.Packages.props <<X
<Project>
  <PropertyGroup><ManagePackageVersionsCentrally>true</ManagePackageVersionsCentrally></PropertyGroup>
  <ItemGroup>
    <PackageVersion Include="ProofHelper" Version="1.0.0" />
    <PackageVersion Include="Microsoft.NET.Test.Sdk" Version="17.12.0" />
    <PackageVersion Include="xunit" Version="2.9.2" />
    <PackageVersion Include="xunit.runner.visualstudio" Version="2.8.2" />
  </ItemGroup>
</Project>
X
cat > Lib/Lib.csproj <<X
<Project Sdk="Microsoft.NET.Sdk">
  <ItemGroup><PackageReference Include="ProofHelper" /></ItemGroup>
</Project>
X
# File.ReadAllText needs ImplicitUsings (System.IO) from Directory.Build.props
printf 'namespace Lib;\npublic static class M\n{\n    public static int Twice(int x) => x * 2 * ProofHelper.H.One();\n    public static bool Exists(string p) => File.Exists(p);\n}\n' > Lib/M.cs
cat > Lib.Tests/Lib.Tests.csproj <<X
<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup><IsPackable>false</IsPackable></PropertyGroup>
  <ItemGroup>
    <PackageReference Include="Microsoft.NET.Test.Sdk" />
    <PackageReference Include="xunit" />
    <PackageReference Include="xunit.runner.visualstudio" />
  </ItemGroup>
  <ItemGroup><ProjectReference Include="../Lib/Lib.csproj" /></ItemGroup>
</Project>
X
printf 'using Xunit;\nnamespace Lib.Tests;\npublic class MTests { [Fact] public void T() => Assert.Equal(4, Lib.M.Twice(2)); }\n' > Lib.Tests/MTests.cs
cat > Tools/Tools.csproj <<X
<Project Sdk="Microsoft.Build.NoTargets">
</Project>
X
$D new sln -n S >/dev/null && $D sln add Lib/Lib.csproj Lib.Tests/Lib.Tests.csproj Tools/Tools.csproj >/dev/null
find . -type f | grep -vE '/(bin|obj)/' | sort
