#!/usr/bin/env bash
# Preview benchmark: soffice headless -> PDF -> PNG (pdftoppm), cold vs warm, concurrency.
# Usage: preview/bench.sh   (from spikes/office)
set -u
cd "$(dirname "$0")/.."
SOFFICE=/opt/homebrew/bin/soffice
OUT=out/preview; mkdir -p "$OUT"
PROFILE=/tmp/hearth-lo-profile        # dedicated profile, isolated from the user's LibreOffice
now() { python3 -c 'import time;print(time.time())'; }
el() { python3 -c "print(f'{$2-$1:.2f}')"; }

conv() { # $1 file, $2 profile dir
  "$SOFFICE" -env:UserInstallation=file://$2 --headless --norestore --nolockcheck \
    --convert-to pdf --outdir "$OUT/${1##*.}" "$1" >/dev/null 2>&1
}

echo "## tools"; for t in pdftoppm sips qlmanage magick; do printf '%-10s %s\n' $t "$(command -v $t || echo missing)"; done

echo "## cold (fresh profile) vs warm (profile exists), sequential, one process per file"
for f in fixtures/sample.xlsx fixtures/sample.pptx fixtures/sample.docx; do
  rm -rf "$PROFILE"
  t0=$(now); conv "$f" "$PROFILE"; t1=$(now)
  conv "$f" "$PROFILE"; t2=$(now)
  conv "$f" "$PROFILE"; t3=$(now)
  e=${f##*.}
  pages=$(pdfinfo "$OUT/$e/sample.pdf" 2>/dev/null | awk '/Pages/{print $2}')
  t4=$(now); pdftoppm -png -r 80 -f 1 -l 1 -singlefile "$OUT/$e/sample.pdf" "$OUT/$e-p1"; t5=$(now)
  echo "$f: cold=$(el $t0 $t1)s warm=$(el $t1 $t2)s warm2=$(el $t2 $t3)s pages=$pages pdftoppm(p1)=$(el $t4 $t5)s"
done
# given slide (slide 3) from the deck
pdftoppm -png -r 80 -f 3 -l 3 -singlefile "$OUT/pptx/sample.pdf" "$OUT/pptx-slide3"

cp fixtures/sample.docx fixtures/copy_a.docx; cp fixtures/sample.docx fixtures/copy_b.docx
echo "## batch: 5 files in ONE soffice invocation (warm profile)"
t0=$(now); "$SOFFICE" -env:UserInstallation=file://$PROFILE --headless --norestore \
  --convert-to pdf --outdir "$OUT/batch" fixtures/sample.xlsx fixtures/sample.pptx fixtures/sample.docx fixtures/copy_a.docx fixtures/copy_b.docx >/dev/null 2>&1; t1=$(now)
echo "batch5=$(el $t0 $t1)s -> $(ls "$OUT/batch" | tr '\n' ' ') (note: same basename = overwrite)"; rm -f fixtures/copy_?.docx

echo "## concurrency: 3 parallel soffice with the SAME profile"
rm -rf "$OUT/par_same"; mkdir -p "$OUT/par_same"
t0=$(now)
for f in fixtures/sample.xlsx fixtures/sample.pptx fixtures/sample.docx; do
  ( "$SOFFICE" -env:UserInstallation=file://$PROFILE --headless --norestore --convert-to pdf --outdir "$OUT/par_same/${f##*.}" "$f" >"$OUT/par_same/$(basename $f).log" 2>&1; echo "  $(basename $f) exit=$?" ) &
done; wait; t1=$(now)
echo "same-profile parallel: $(el $t0 $t1)s, produced: $(ls "$OUT"/par_same/*/*.pdf 2>/dev/null | wc -l | tr -d " ")/3"

echo "## concurrency: 3 parallel soffice with SEPARATE profiles (warm copies)"
for i in 1 2 3; do rm -rf "$PROFILE-$i"; cp -R "$PROFILE" "$PROFILE-$i"; done
rm -rf "$OUT/par_sep"; mkdir -p "$OUT/par_sep"
t0=$(now); i=0
for f in fixtures/sample.xlsx fixtures/sample.pptx fixtures/sample.docx; do
  i=$((i+1)); ( "$SOFFICE" -env:UserInstallation=file://$PROFILE-$i --headless --norestore --convert-to pdf --outdir "$OUT/par_sep/${f##*.}" "$f" >/dev/null 2>&1; echo "  $(basename $f) exit=$?" ) &
done; wait; t1=$(now)
echo "separate-profile parallel: $(el $t0 $t1)s, produced: $(ls "$OUT"/par_sep/*/*.pdf 2>/dev/null | wc -l | tr -d " ")/3"

echo "## macOS alternatives (no LibreOffice)"
t0=$(now); qlmanage -t -s 800 -o "$OUT/ql" fixtures/sample.docx >/dev/null 2>&1 || mkdir -p "$OUT/ql"; t1=$(now)
echo "qlmanage thumbnail docx: $(el $t0 $t1)s -> $(ls "$OUT/ql" 2>/dev/null | tr '\n' ' ')"
t0=$(now); sips -s format png "$OUT/pptx/sample.pdf" --out "$OUT/sips-pptx-p1.png" >/dev/null 2>&1; t1=$(now)
echo "sips pdf->png (page 1 only): $(el $t0 $t1)s exit ok: $([ -f "$OUT/sips-pptx-p1.png" ] && echo yes || echo no)"
