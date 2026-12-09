#!/bin/bash
source /tmp/dn-env.sh
D=/tmp/dotnet/dotnet
cd /tmp/csharp-proofs/r4/i2
mk() {
  rm -rf $1; mkdir -p $1
  printf '<Project Sdk="Microsoft.NET.Sdk">\n  <PropertyGroup><TargetFramework>net9.0</TargetFramework><Nullable>disable</Nullable></PropertyGroup>\n</Project>\n' > $1/$1.csproj
  printf 'namespace P;\npublic static class C\n{\n    %s\n}\n' "$2" > $1/C.cs
  $D build $1/$1.csproj > $1.log 2>&1; ec=$?
  echo "== $1: exit=$ec"; sed -n 4p $1/C.cs
  grep -E '(error|warning) [A-Z]+[0-9]+' $1.log | sed -E 's#^.*/C\.cs#C.cs#; s# \[.*\]$##' | sort -u
}
mk decl_orig  'public static string F(string a) { string c = a ?? throw new System.ArgumentNullException(); return c; }'
mk decl_mut   'public static string F(string a) { string c = throw new System.ArgumentNullException(); return c; }'
mk ret_orig   'public static string F(string a) { return a ?? throw new System.ArgumentNullException(); }'
mk ret_mut    'public static string F(string a) { return throw new System.ArgumentNullException(); }'
mk arg_orig   'public static int F(string a) { return G(a ?? throw new System.ArgumentNullException()); } static int G(string s) => s.Length;'
mk arg_mut    'public static int F(string a) { return G(throw new System.ArgumentNullException()); } static int G(string s) => s.Length;'
mk body_orig  'public static string F(string a) => a ?? throw new System.ArgumentNullException();'
mk body_mut   'public static string F(string a) => throw new System.ArgumentNullException();'
mk lam_orig   'public static System.Func<string, string> F = a => a ?? throw new System.ArgumentNullException();'
mk lam_mut    'public static System.Func<string, string> F = a => throw new System.ArgumentNullException();'
mk asg_orig   'static string _s; public static void F(string a) { _s = a ?? throw new System.ArgumentNullException(); }'
mk asg_mut    'static string _s; public static void F(string a) { _s = throw new System.ArgumentNullException(); }'
