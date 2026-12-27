#!/usr/bin/env bash
# Prenosi vsake izdaje z GitHuba in ocena, koliko namestitev se je posodobilo.
# Program sam ne šteje ničesar; to so števci, ki jih GitHub vodi za vsako datoteko izdaje.
# Potrebuje samo prijavljen `gh`. Uporaba: bash scripts/stevilo-uporabnikov.sh
set -euo pipefail

repo=mstumberger/medene-nalepke

gh api --paginate "repos/$repo/releases?per_page=100" --jq '
  .[] | select(.draft | not)
  | "\(.tag_name)  (\(.published_at[:10]))",
    (.assets[] | "  \(.download_count)\t\(.name)"),
    "  Posodobljene namestitve (ocena): " +
      if IN(.tag_name; "v1.0.0", "v1.0.1", "v1.0.2") then "ni podatka, posodabljanja še ni bilo"
      else ([.assets[] | select(.name == "SHA256SUMS.txt") | .download_count] | add // 0 | tostring) end,
    ""'

cat <<'OPOMBA'
Kaj pomeni ocena: število prenosov datoteke SHA256SUMS.txt te izdaje.
- Program jo prenese, ko uporabnik klikne »Posodobi in znova zaženi«, ne ob dnevnem
  preverjanju. Dnevno preverjanje prebere samo podatke o zadnji izdaji in ne poveča nobenega števca.
- Samodejno posodabljanje ima šele različica 1.0.2, zato je ocena mogoča od izdaje v1.0.3 naprej.
- To so prenosi, ne ljudje: ponovljen poskus šteje znova, ročni prenos te datoteke (tudi avtorjev
  preizkus) prav tako, en človek pa ima lahko več računalnikov.
- Kdor program samo uporablja in ne posodobi, ni viden nikjer. Kdor ga prenese prvič, je pri .exe,
  -linux-x86_64 ali .deb; tam so šteti tudi prenosi zaradi posodobitve.
OPOMBA
