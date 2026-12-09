#!/bin/bash
# Root project layout: Lib.csproj and Calc.cs at the root, the xunit project in Tests/.
source /tmp/dn-env.sh
set -x
R=$1; rm -rf $R; mkdir -p $R && cd $R
dotnet new classlib -n Lib -o . >/dev/null; rm -f Class1.cs
dotnet new xunit -n Tests -o Tests >/dev/null; rm -f Tests/UnitTest1.cs
cat > Calc.cs <<'CS'
namespace Lib;
public static class Calc
{
    public static int Sign(int x)
    {
        if (x > 0) return 1;
        return 0;
    }
}
CS
cat > Tests/CalcTests.cs <<'CS'
namespace Tests;
public class CalcTests
{
    [Fact] public void Pos() => Assert.Equal(1, Lib.Calc.Sign(5));
    [Fact] public void Zero() => Assert.Equal(0, Lib.Calc.Sign(0));
}
CS
dotnet add Tests/Tests.csproj reference Lib.csproj >/dev/null
dotnet new sln -n Sol >/dev/null
dotnet sln Sol.sln add Lib.csproj Tests/Tests.csproj >/dev/null
# The root Lib.csproj glob also takes Tests/**/*.cs (CS0246 'Fact', see probe-build-noremove.log).
sed -i '' 's#</Project>#  <ItemGroup>\n    <Compile Remove="Tests/**" />\n  </ItemGroup>\n\n</Project>#' Lib.csproj
cat Lib.csproj
dotnet build Sol.sln > build.log 2>&1; echo "root prebuild exit=$?"
