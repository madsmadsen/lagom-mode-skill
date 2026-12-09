#!/bin/bash
source /tmp/dn-env.sh
D=/tmp/dotnet/dotnet
R=/tmp/csharp-proofs/d5/sol; rm -rf $R; mkdir -p $R; cd $R
$D new classlib -n Lib -o Lib >/dev/null 2>&1; rm Lib/Class1.cs
cat > Lib/Calc.cs <<X
namespace Lib;
public static class Calc
{
    public static int Shared(int x)
    {
        if (x > 0)
        {
            return x * 2;
        }
        return 0;
    }

    public static int OnlyA(int x) => x + 1;

    public static int OnlyB(int x) => x - 1;
}
X
for t in A B; do
  $D new xunit -n Lib.Tests$t -o Lib.Tests$t >/dev/null 2>&1; rm Lib.Tests$t/UnitTest1.cs
  $D add Lib.Tests$t reference Lib/Lib.csproj >/dev/null
done
cat > Lib.TestsA/ATests.cs <<X
namespace Lib.TestsA;
public class ATests
{
    [Fact] public void Positive() => Assert.Equal(4, Lib.Calc.Shared(2));
    [Fact] public void A() => Assert.Equal(3, Lib.Calc.OnlyA(2));
}
X
cat > Lib.TestsB/BTests.cs <<X
namespace Lib.TestsB;
public class BTests
{
    [Fact] public void Zero() => Assert.Equal(0, Lib.Calc.Shared(0));
    [Fact] public void B() => Assert.Equal(1, Lib.Calc.OnlyB(2));
}
X
$D new sln -n Sol >/dev/null; $D sln add Lib/Lib.csproj Lib.TestsA/Lib.TestsA.csproj Lib.TestsB/Lib.TestsB.csproj >/dev/null
echo '$ dotnet test --collect:"XPlat Code Coverage" -- DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov'
$D test --collect:"XPlat Code Coverage" -- DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov > test.log 2>&1; echo exit=$?
grep -E 'Passed!|Failed!|coverage\.info' test.log | sed "s#$R#.#; s#/private/tmp/csharp-proofs/d5/sol#.#"
echo "$ find . -name 'coverage.info'"; find . -name coverage.info
nl -ba Lib/Calc.cs
for f in $(find . -name coverage.info); do
  echo "=== $f"; grep -E '^SF:' $f
  awk '/^FN:/{fn=$0} /^FN:4,/{p=1} /^DA:/{if($0 ~ /^DA:([5-9]|10|11),/) print} ' $f
  grep -E '^(FN|FNDA):.*Shared|^DA:([5-9]|1[0-5]),|^BRDA:6' $f
done
