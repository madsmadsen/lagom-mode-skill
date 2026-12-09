#!/bin/bash
source /tmp/dn-env.sh
set -x
cd /tmp/csharp-proofs/r4/i3; rm -rf a b c
# (a) collector only in Directory.Build.props
mkdir a && cd a
dotnet new sln -n S >/dev/null
dotnet new classlib -n Lib -o Lib >/dev/null
dotnet new xunit -n Lib.Tests -o Lib.Tests >/dev/null
sed -i '' '/coverlet.collector/d' Lib.Tests/Lib.Tests.csproj
cat > Directory.Build.props <<'X'
<Project>
  <ItemGroup>
    <PackageReference Include="coverlet.collector" Version="6.0.2" />
  </ItemGroup>
</Project>
X
cat > Lib/Class1.cs <<'CS'
namespace Lib;
public static class Calc { public static int Sign(int x) { if (x > 0) return 1; return 0; } }
CS
cat > Lib.Tests/UnitTest1.cs <<'CS'
namespace Lib.Tests;
public class UnitTest1 { [Fact] public void Pos() => Assert.Equal(1, Lib.Calc.Sign(5)); }
CS
dotnet add Lib.Tests/Lib.Tests.csproj reference Lib/Lib.csproj >/dev/null
dotnet sln S.sln add Lib/Lib.csproj Lib.Tests/Lib.Tests.csproj >/dev/null
cat Lib.Tests/Lib.Tests.csproj
grep -c coverlet Lib.Tests/Lib.Tests.csproj
dotnet restore S.sln; echo "restore exit=$?"
grep -o '"coverlet.collector/[0-9.]*"' Lib.Tests/obj/project.assets.json | sort -u
grep -o '"coverlet.collector/[0-9.]*"' Lib/obj/project.assets.json | sort -u
dotnet test S.sln --no-restore --collect "XPlat Code Coverage" --results-directory /tmp/csharp-proofs/r4/i3/a/raw -- DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov; echo "test exit=$?"
find raw -name coverage.info
# (b) templates
cd /tmp/csharp-proofs/r4/i3; mkdir b && cd b
for t in xunit nunit mstest; do dotnet new $t -n T$t -o T$t >/dev/null; echo "new $t exit=$?"; echo "---- T$t/T$t.csproj"; cat T$t/T$t.csproj; echo "---- grep Microsoft.NET.Test.Sdk:"; grep -n 'Microsoft.NET.Test.Sdk\|Sdk=' T$t/T$t.csproj; done
dotnet new mstest --help 2>&1 | grep -i -A4 'sdk'
# (c) classlib without Test.Sdk
cd /tmp/csharp-proofs/r4/i3; mkdir c && cd c
dotnet new classlib -n L -o . >/dev/null
dotnet test > test.log 2>&1; echo "classlib dotnet test exit=$?"
cat test.log
