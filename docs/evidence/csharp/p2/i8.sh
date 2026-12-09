#!/bin/bash
source /tmp/dn-env.sh
D=/tmp/dotnet/dotnet
SKIP_LINK=".git .hg .svn .idea .venv venv target dist build out coverage .metrics __pycache__ .pytest_cache .mypy_cache .clj-kondo .gradle"
skipped() { local n=$1; shift; for s in $SKIP_LINK "$@"; do [ "$n" = "$s" ] && return 0; done; return 1; }
inlist() { local n=$1; shift; for s in "$@"; do [ "$n" = "$s" ] && return 0; done; return 1; }
lnk() { ln -s "$(realpath "$2")" "$1"; }
mutate() { sed 's/        return 0;/        return 1;/' "$1"; }   # literal 0 -> 1 on Calc.cs line 10

# Variant A: the MU-44 layout of the plan (M5 items 1-3) on top of today's link/overlay rules
build_mu44() { # worker root rel
  local W=$1 R=$2 REL=$3; mkdir -p $W
  local projdirs=$(cd $R && find . \( -name target -o -name bin -o -name obj -o -name .git \) -prune -o -name '*.csproj' -print | xargs -n1 dirname | sed 's#^\./##' | sort -u)
  local first=$(for p in $projdirs; do echo ${p%%/*}; done | sort -u)
  local cfg=""
  for f in $R/*.sln $R/*.slnx $R/global.json $R/Directory.Build.props $R/Directory.Build.targets $R/Directory.Packages.props $R/NuGet.config $R/nuget.config; do
    [ -f "$f" ] && { cp "$f" $W/; cfg="$cfg $(basename $f)"; echo "  copy   $(basename $f)"; }
  done
  for e in $(ls -A $R); do
    skipped $e TestResults && { echo "  skip   $e"; continue; }
    inlist $e $cfg $first && continue
    lnk $W/$e $R/$e; echo "  link   $e"
  done
  for p in $projdirs; do
    mkdir -p $W/$p $W/$p/bin $W/$p/obj; echo "  real   $p/ (with real empty bin/ obj/)"
    for e in $(ls -A $R/$p); do
      case $e in bin|obj|TestResults) echo "  skip   $p/$e"; continue;; *.csproj) cp $R/$p/$e $W/$p/; echo "  copy   $p/$e"; continue;; esac
      [ "$p/$e" = "$REL" ] && continue
      lnk $W/$p/$e $R/$p/$e; echo "  link   $p/$e"
    done
  done
  mutate $R/$REL > $W/$REL; echo "  real   $REL (mutated: line 10 'return 0;' -> 'return 1;')"
}

R=$(realpath /tmp/csharp-proofs/d5/sol); REL=Lib/Calc.cs
W=$R/target/.csharp/mutation-workers/run-1/worker-0
rm -rf $R/target
echo "######## A: MU-44 worker at target/.csharp/mutation-workers/run-1/worker-0 under d5/sol"
build_mu44 $W $R $REL
echo '$ find worker -maxdepth 2 (type: l=link, f=file, d=dir)'; (cd $W && find . -maxdepth 2 -not -path './*/.local*' -exec stat -f '%HT %N' {} \; | sed 's/Symbolic Link/l/; s/Regular File/f/; s/Directory/d/' | sort -k2)
echo '$ diff <(sed -n 10p Lib/Calc.cs) <(sed -n 10p worker/Lib/Calc.cs)'; diff <(sed -n 10p $R/$REL) <(sed -n 10p $W/$REL)
echo '$ dotnet test <worker>/Sol.sln'
(cd $W && $D test Sol.sln > /tmp/csharp-proofs/p2/i8A-test.log 2>&1; echo exit=$?)
grep -E 'error|Passed!|Failed!|\[FAIL\]|Assert.Equal|Expected|Actual|Build succeeded' /tmp/csharp-proofs/p2/i8A-test.log | sed "s#$W#<worker>#g; s#$R#<root>#g" | sort -u
echo "worker bin/obj written? $(ls $W/Lib/obj | head -3 | tr '\n' ' ') | Lib/bin real dir: $(stat -f %HT $W/Lib/bin)"
echo "worker Lib.dll built from mutant: $(ls -la $W/Lib/bin/Debug/net9.0/Lib.dll | awk '{print $6,$7,$8}')"
echo "root Lib.dll untouched (mtime): $(ls -la $R/Lib/bin/Debug/net9.0/Lib.dll | awk '{print $6,$7,$8}')"
echo "root Lib.TestsA/obj/project.assets.json mentions target/.csharp: $(grep -c 'target/.csharp' $R/Lib.TestsA/obj/project.assets.json)"
echo '$ (control) same worker with the original bytes of Calc.cs: dotnet test <worker>/Sol.sln'
cp $R/$REL $W/$REL
(cd $W && $D test Sol.sln > /tmp/csharp-proofs/p2/i8A-control.log 2>&1; echo exit=$?)
grep -E 'error|Passed!|Failed!' /tmp/csharp-proofs/p2/i8A-control.log | sort -u
mutate $R/$REL > $W/$REL
echo '$ cd <root> && dotnet build   (worker still present, built)'
(cd $R && $D build > /tmp/csharp-proofs/p2/i8A-rootbuild.log 2>&1; echo exit=$?)
grep -E 'error|Build succeeded|Error\(s\)' /tmp/csharp-proofs/p2/i8A-rootbuild.log | sort -u
echo '$ cd <root> && dotnet test  (root tests still pass against the original Calc.cs)'
(cd $R && $D test > /tmp/csharp-proofs/p2/i8A-roottest.log 2>&1; echo exit=$?)
grep -E 'error|Passed!|Failed!' /tmp/csharp-proofs/p2/i8A-roottest.log | sort -u

echo
echo "######## B: today's workers.rs rules unchanged (no MU-44), on a copy p2/solB of d5/sol (built)"
B=$(realpath /tmp/csharp-proofs/p2)/solB; rm -rf $B; cp -R $R $B; rm -rf $B/target $B/*/TestResults
(cd $B && $D build > /dev/null 2>&1; echo "solB prebuild exit=$?")
W=$B/target/mutation-workers/run-1/worker-0; mkdir -p $W
# build_worker: copy_configs (no C# names in CONFIGS), link_children(worker, root, skip=[Lib]), overlay
for e in $(ls -A $B); do skipped $e Lib && { echo "  skip   $e"; continue; }; lnk $W/$e $B/$e; echo "  link   $e"; done
mkdir -p $W/Lib; for e in $(ls -A $B/Lib); do [ $e = Calc.cs ] && continue; lnk $W/Lib/$e $B/Lib/$e; echo "  link   Lib/$e"; done
mutate $B/$REL > $W/$REL; echo "  real   $REL (mutated)"
cp $B/Lib.TestsB/obj/project.assets.json /tmp/csharp-proofs/p2/i8B-assets-before.json
echo '$ dotnet test <worker>/Sol.sln'
(cd $W && $D test Sol.sln > /tmp/csharp-proofs/p2/i8B-test.log 2>&1; echo exit=$?)
grep -E 'error|warn|Passed!|Failed!|Build succeeded' /tmp/csharp-proofs/p2/i8B-test.log | sed "s#$W#<worker>#g; s#$B#<root>#g" | sort -u | head -20
echo "root Lib.TestsB/obj/project.assets.json changed by the worker run: $(cmp -s $B/Lib.TestsB/obj/project.assets.json /tmp/csharp-proofs/p2/i8B-assets-before.json && echo no || echo yes)"
echo "root Lib.TestsB/obj/project.assets.json mentions mutation-workers: $(grep -c mutation-workers $B/Lib.TestsB/obj/project.assets.json)"
echo '$ cd <solB root> && dotnet build'
(cd $B && $D build > /tmp/csharp-proofs/p2/i8B-rootbuild.log 2>&1; echo exit=$?)
grep -E 'error|Build succeeded|Error\(s\)' /tmp/csharp-proofs/p2/i8B-rootbuild.log | sed "s#$B#<root>#g" | sort -u | head
