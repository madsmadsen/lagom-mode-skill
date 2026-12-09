#!/bin/bash
source /tmp/dn-env.sh
D=/tmp/dotnet/dotnet
B=/tmp/csharp-proofs/w11; R=$B/root; C=$B/copies
rm -rf $R/.local $C; mkdir -p $C
ROOTFILES=(Directory.Build.props Directory.Packages.props global.json nuget.config)
res() { # dir label
  ( cd $1 && $D test > test.log 2>&1; ec=$?
    echo "== $2: exit=$ec"
    grep -E 'Passed!|Failed!|error [A-Z]+[0-9]+|warning NU[0-9]+' test.log | sed -E "s#$B/##g; s#/private##g" | sed -E 's/^ +//' | sort -u | head -8 )
}
cold() { rm -rf /tmp/nuget-packages/proofhelper /tmp/nuget-packages/microsoft.build.notargets; }
copy() { # dest, files to include...
  local d=$1; shift; mkdir -p $d
  rsync -a --exclude bin/ --exclude obj/ --exclude TestResults/ --exclude '*.log' $R/S.sln $R/Lib $R/Lib.Tests $R/Tools $d/
  for f in "$@"; do cp $R/$f $d/; done
}
echo "######## original root (cold cache for ProofHelper and NoTargets)"; cold; res $R "E0 original"
for cache in warm cold; do
  echo "######## out-of-tree copies under $C, cache=$cache (warm = ProofHelper and NoTargets already in NUGET_PACKAGES)"
  [ $cache = cold ] && cold; copy $C/$cache-none; [ $cache = cold ] && cold; res $C/$cache-none "sln + project folders only"
  [ $cache = cold ] && cold; copy $C/$cache-all "${ROOTFILES[@]}" ; cp -R $R/localfeed $C/$cache-all/; res $C/$cache-all "all four root files + localfeed"
  [ $cache = cold ] && cold; copy $C/$cache-all-nofeed "${ROOTFILES[@]}"; res $C/$cache-all-nofeed "all four root files, no localfeed folder"
  for miss in "${ROOTFILES[@]}"; do
    keep=(); for f in "${ROOTFILES[@]}"; do [ $f != $miss ] && keep+=($f); done
    [ $cache = cold ] && cold; copy $C/$cache-no-$miss "${keep[@]}"; cp -R $R/localfeed $C/$cache-no-$miss/
    res $C/$cache-no-$miss "all but $miss (+ localfeed)"
  done
done
echo "######## in-tree worker: sln + project folders only, under root/target/.csharp/mutation-workers/run-1/worker-0 (cold)"
W=$R/target/.csharp/mutation-workers/run-1/worker-0; cold; copy $W; res $W "in-tree worker, no root files"
rm -rf $R/target
