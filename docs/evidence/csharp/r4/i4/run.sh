#!/bin/bash
source /tmp/dn-env.sh
set -x
cd /tmp/csharp-proofs/r4/i4; rm -rf s
mkdir s && cd s
dotnet new sln -n S >/dev/null
dotnet new classlib -n Lib -o Lib >/dev/null
dotnet new xunit -n Lib.Tests -o Lib.Tests >/dev/null
cat > Lib/Class1.cs <<'CS'
namespace Lib;
public static class B
{
    public static int Nested(int x)
    {
        if (x > 0)
        {
            if (x > 100) return 2;
            return 1;
        }
        return 0;
    }
    public static int NeverCalled(int x)
    {
        if (x > 0) return 1;
        return 0;
    }
}
CS
cat > Lib.Tests/UnitTest1.cs <<'CS'
namespace Lib.Tests;
public class UnitTest1 { [Fact] public void Neg() => Assert.Equal(0, Lib.B.Nested(-1)); }
CS
dotnet add Lib.Tests/Lib.Tests.csproj reference Lib/Lib.csproj >/dev/null
dotnet sln S.sln add Lib/Lib.csproj Lib.Tests/Lib.Tests.csproj >/dev/null
dotnet restore S.sln >/dev/null; echo "restore exit=$?"
dotnet test S.sln --no-restore --collect "XPlat Code Coverage" --results-directory /tmp/csharp-proofs/r4/i4/s/raw -- DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov; echo "test exit=$?"
cat -n Lib/Class1.cs
f=$(find raw -name coverage.info); echo "$f"; cat "$f"
