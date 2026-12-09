#!/bin/bash
source /tmp/dn-env.sh
set -x
cd /tmp/csharp-proofs/r4/i1; rm -rf s mixed
mkdir s && cd s
dotnet new sln --format slnx -n X; echo "new sln exit=$?"
dotnet new classlib -n Lib -o Lib; echo "classlib exit=$?"
dotnet new xunit -n Lib.Tests -o Lib.Tests; echo "xunit exit=$?"
cat > Lib/Class1.cs <<'CS'
namespace Lib;
public static class Calc { public static int Sign(int x) { if (x > 0) return 1; return 0; } }
CS
cat > Lib.Tests/UnitTest1.cs <<'CS'
namespace Lib.Tests;
public class UnitTest1 { [Fact] public void Pos() => Assert.Equal(1, Lib.Calc.Sign(5)); }
CS
dotnet add Lib.Tests/Lib.Tests.csproj reference Lib/Lib.csproj; echo "addref exit=$?"
dotnet sln X.slnx add Lib/Lib.csproj Lib.Tests/Lib.Tests.csproj; echo "sln add exit=$?"
ls; cat X.slnx
dotnet restore X.slnx; echo "restore exit=$?"
dotnet test X.slnx --no-restore --collect "XPlat Code Coverage" --results-directory r/raw -- DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov; echo "test exit=$?"
find r/raw -name coverage.info
f=$(find r/raw -name coverage.info | head -1); [ -n "$f" ] && grep -E '^(SF|DA|BRDA)' "$f"
cd ..; mkdir mixed && cd mixed
cp -R ../s/Lib ../s/Lib.Tests ../s/X.slnx .
rm -rf Lib/bin Lib/obj Lib.Tests/bin Lib.Tests/obj
dotnet new sln -n Y; dotnet sln Y.sln add Lib/Lib.csproj Lib.Tests/Lib.Tests.csproj
ls
dotnet test > plain.log 2>&1; echo "mixed plain dotnet test exit=$?"
cat plain.log
