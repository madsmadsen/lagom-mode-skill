#!/bin/bash
source /tmp/dn-env.sh
D=/tmp/dotnet/dotnet
cd /tmp/csharp-proofs/m5
mk() { # name body
  rm -rf $1; mkdir -p $1
  cat > $1/$1.csproj <<X
<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <TargetFramework>net9.0</TargetFramework>
    <Nullable>enable</Nullable>
    $3
  </PropertyGroup>
</Project>
X
  printf 'namespace P;\npublic static class C\n{\n    public static bool F(int x, object? o) => %s;\n}\n' "$2" > $1/C.cs
}
cases=(
 "orig1|x is 1 or 2"
 "mut1|x is 1 and 2"
 "orig2|o is string or int"
 "mut2|o is string and int"
 "orig3|x is > 0 and < 10"
 "mut3|x is > 0 or < 10"
 "orig4|o is null"
 "mut4|o is not null"
 "orig5|o is not null"
 "mut5|o is null"
 "x1orig|o is System.IDisposable or System.IComparable"
 "x1mut|o is System.IDisposable and System.IComparable"
 "x2orig|x is 1 or > 5"
 "x2mut|x is 1 and > 5"
 "x3orig|x is < 0 or > 10"
 "x3mut|x is < 0 and > 10"
 "x4orig|x is >= 0 and <= 5"
 "x4mut|x is >= 0 or <= 5"
 "x5orig|x is > 0 and not 5"
 "x5mut|x is > 0 or not 5"
)
for twae in "" "<TreatWarningsAsErrors>true</TreatWarningsAsErrors>"; do
  if [ -n "$twae" ]; then echo "######## TreatWarningsAsErrors=true"; else echo "######## TreatWarningsAsErrors unset"; fi
  for c in "${cases[@]}"; do
    n=${c%%|*}; e=${c#*|}
    mk $n "$e" "$twae"
    $D build $n/$n.csproj > $n.log 2>&1; ec=$?
    echo "== $n: \`$e\` exit=$ec"
    grep -E '(error|warning) [A-Z]+[0-9]+' $n.log | sed -E 's#^.*/C\.cs#C.cs#; s# \[.*\]$##' | sort -u
  done
done
