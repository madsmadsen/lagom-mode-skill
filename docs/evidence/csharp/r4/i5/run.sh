#!/bin/bash
source /tmp/dn-env.sh
D=/tmp/dotnet/dotnet
L=/tmp/csharp-proofs/r4/i5
SKIP_LINK=".git .hg .svn .idea .venv venv target dist build out coverage .metrics __pycache__ .pytest_cache .mypy_cache .clj-kondo .gradle"
skipped() { local n=$1; shift; for s in $SKIP_LINK "$@"; do [ "$n" = "$s" ] && return 0; done; return 1; }
lnk() { ln -s "$(realpath "$2")" "$1"; }
mutate() { sed 's/        return 0;/        return 1;/' "$1"; }   # Calc.cs line 7: literal 0 -> 1, killed by CalcTests.Zero
show() { (cd $1 && find . -maxdepth 2 -not -path './.local*' -not -path './*/.local*' -exec stat -f '%HT %N' {} \; | sed 's/Symbolic Link/l/; s/Regular File/f/; s/Directory/d/' | sort -k2 | tr '\n' ' '); echo; }
REL=Calc.cs

# A: MU-44 for the root AND each folder below it: copy csproj/sln at root and in Tests/, real empty bin/obj in both.
build_A() { local W=$1 R=$2; mkdir -p $W
  for e in $(ls -A $R); do
    skipped $e TestResults bin obj && { echo "  skip   $e"; continue; }
    [ $e = $REL ] && continue
    case $e in *.csproj|*.sln|*.slnx) cp $R/$e $W/; echo "  copy   $e"; continue;; Tests) continue;; esac
    lnk $W/$e $R/$e; echo "  link   $e"
  done
  mkdir -p $W/bin $W/obj; echo "  real   bin/ obj/ (empty)"
  mkdir -p $W/Tests/bin $W/Tests/obj; echo "  real   Tests/ with real empty bin/ obj/"
  for e in $(ls -A $R/Tests); do
    case $e in bin|obj|TestResults) echo "  skip   Tests/$e"; continue;; *.csproj) cp $R/Tests/$e $W/Tests/; echo "  copy   Tests/$e"; continue;; esac
    lnk $W/Tests/$e $R/Tests/$e; echo "  link   Tests/$e"
  done
  mutate $R/$REL > $W/$REL; echo "  real   $REL (mutated)"
}
# B: the plan's MU-44 as written (folders BELOW the root only): root csproj/sln copied, root bin/obj linked
#    (not in SKIP_LINK), Tests/ real with copied csproj and real empty bin/obj.
build_B() { local W=$1 R=$2; mkdir -p $W
  for e in $(ls -A $R); do
    skipped $e && { echo "  skip   $e"; continue; }
    [ $e = $REL ] && continue
    case $e in *.csproj|*.sln|*.slnx) cp $R/$e $W/; echo "  copy   $e"; continue;; Tests) continue;; esac
    lnk $W/$e $R/$e; echo "  link   $e"
  done
  mkdir -p $W/Tests/bin $W/Tests/obj; echo "  real   Tests/ with real empty bin/ obj/"
  for e in $(ls -A $R/Tests); do
    case $e in bin|obj|TestResults) echo "  skip   Tests/$e"; continue;; *.csproj) cp $R/Tests/$e $W/Tests/; echo "  copy   Tests/$e"; continue;; esac
    lnk $W/Tests/$e $R/Tests/$e; echo "  link   Tests/$e"
  done
  mutate $R/$REL > $W/$REL; echo "  real   $REL (mutated)"
}

for V in A B; do
  R=$L/root$V; echo "######## $V: root $R"
  $L/setup.sh $R > $L/setup-$V.log 2>&1; grep 'prebuild' $L/setup-$V.log
  W=$R/target/.csharp/mutation-workers/run-1/worker-0
  build_$V $W $R
  echo '$ worker tree:'; show $W
  echo "\$ diff root/Calc.cs worker/Calc.cs"; diff $R/$REL $W/$REL
  cp $R/obj/project.assets.json $L/$V-root-assets-before.json
  dll_before=$(stat -f %m $R/bin/Debug/net9.0/Lib.dll)
  echo '$ cd <worker> && dotnet test Sol.sln'
  (cd $W && $D test Sol.sln > $L/$V-test.log 2>&1; echo exit=$?)
  grep -E 'error|Passed!|Failed!|\[FAIL\]|Expected|Actual' $L/$V-test.log | sed "s#$W#<worker>#g; s#$R#<root>#g" | sort -u | head -12
  echo "root obj/project.assets.json changed: $(cmp -s $R/obj/project.assets.json $L/$V-root-assets-before.json && echo no || echo yes); mentions mutation-workers: $(grep -c mutation-workers $R/obj/project.assets.json)"
  echo "root bin/Debug/net9.0/Lib.dll rewritten by the worker run: $([ $(stat -f %m $R/bin/Debug/net9.0/Lib.dll) = $dll_before ] && echo no || echo yes)"
  echo '$ (control) worker with the original bytes of Calc.cs: dotnet test Sol.sln'
  cp $R/$REL $W/$REL
  (cd $W && $D test Sol.sln > $L/$V-control.log 2>&1; echo exit=$?)
  grep -E 'error|Passed!|Failed!' $L/$V-control.log | sed "s#$W#<worker>#g; s#$R#<root>#g" | sort -u | head -6
  echo '$ cd <root> && dotnet build Sol.sln   (worker still present)'
  (cd $R && $D build Sol.sln > $L/$V-rootbuild.log 2>&1; echo exit=$?)
  grep -E 'error|Build succeeded|Error\(s\)' $L/$V-rootbuild.log | sed "s#$R#<root>#g" | sort -u | head -5
  echo '$ cd <root> && dotnet test Sol.sln'
  (cd $R && $D test Sol.sln > $L/$V-roottest.log 2>&1; echo exit=$?)
  grep -E 'error|Passed!|Failed!' $L/$V-roottest.log | sed "s#$R#<root>#g" | sort -u | head -5
  echo '$ cd <root> && dotnet test   (plain, Lib.csproj and Sol.sln in one folder)'
  (cd $R && $D test > $L/$V-rootplain.log 2>&1; echo exit=$?)
  grep -E 'error|Passed!|Failed!' $L/$V-rootplain.log | sed "s#$R#<root>#g" | sort -u | head -3
  echo
done
