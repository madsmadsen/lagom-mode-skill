#!/bin/bash
source /tmp/dn-env.sh
D=/tmp/dotnet/dotnet
cd /tmp/csharp-proofs/d7
mk() {
  rm -rf $1; mkdir -p $1
  printf '<Project Sdk="Microsoft.NET.Sdk">\n  <PropertyGroup><TargetFramework>net9.0</TargetFramework><Nullable>disable</Nullable></PropertyGroup>\n</Project>\n' > $1/$1.csproj
  printf 'namespace P;\npublic static class C\n{\n    public static object F()\n    {\n        %s\n    }\n}\n' "$2" > $1/C.cs
  $D build $1/$1.csproj > $1.log 2>&1; ec=$?
  echo "== $1: exit=$ec"; sed -n 6p $1/C.cs
  grep -E '(error|warning) [A-Z]+[0-9]+' $1.log | sed -E 's#^.*/C\.cs#C.cs#; s# \[.*\]$##' | sort -u
}
mk orig   'string a = null; string b = "x"; string c = a ?? b; return c;'
mk ormut  'string a = null; string b = "x"; string c = a || b; return c;'
mk bmut   'string a = null; string b = "x"; string c = b; return c;'
mk nvorig 'int? a = null; int b = 1; int c = a ?? b; return c;'
mk nvor   'int? a = null; int b = 1; int c = a || b; return c;'
mk nvb    'int? a = null; int b = 1; int c = b; return c;'
mk nva    'int? a = null; int b = 1; int c = a; return c;'
