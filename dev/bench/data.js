window.BENCHMARK_DATA = {
  "lastUpdate": 1798884635877,
  "repoUrl": "https://github.com/LimitlessSoft/limitless-ui",
  "entries": {
    "Benchmark": [
      {
        "commit": {
          "author": {
            "name": "Aleksa Ristic",
            "username": "AleksaRistic216",
            "email": "aristiccitsira@gmail.com"
          },
          "committer": {
            "name": "Aleksa Ristic",
            "username": "AleksaRistic216",
            "email": "aristiccitsira@gmail.com"
          },
          "id": "7b50435ae687d7136564cc04eb9a0f8d3dff8f5b",
          "message": "Add CI: sharded tests, benchmarks and branching docs\n\n- tests.yml: on PRs into develop/master; tests built once with nextest and\n  split across 4 self-hosted runners, plus doc tests, png feature tests,\n  demo/bench build; fmt and clippy advisory; single \"CI OK\" gate.\n- benches/: criterion benchmarks for rendering, text, layout and widgets,\n  using the committed DejaVu Sans font in tests/fonts/.\n- benchmarks.yml: nightly, one runner per bench file, history stored on the\n  bench-data orphan branch with charts (tools/bench/update_readme.py).\n- bench-pr.yml: advisory base-vs-PR comparison on the same runner\n  (tools/bench/compare.py).\n- README: CI and branching (develop / master / release/*).\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>",
          "timestamp": "2026-12-08T04:09:42Z",
          "url": "https://github.com/LimitlessSoft/limitless-ui/commit/7b50435ae687d7136564cc04eb9a0f8d3dff8f5b"
        },
        "date": 1796703868988,
        "tool": "cargo",
        "benches": [
          {
            "name": "layout::stack/labels/100",
            "value": 177546,
            "range": "± 21657",
            "unit": "ns/iter"
          },
          {
            "name": "layout::stack/labels/1000",
            "value": 1927143,
            "range": "± 351885",
            "unit": "ns/iter"
          },
          {
            "name": "layout::stack/nested_depth5_fan4",
            "value": 718516,
            "range": "± 176316",
            "unit": "ns/iter"
          },
          {
            "name": "layout::grid/labels_10cols/500",
            "value": 940638,
            "range": "± 168812",
            "unit": "ns/iter"
          },
          {
            "name": "layout::grid/labels_20cols/2000",
            "value": 4413159,
            "range": "± 909400",
            "unit": "ns/iter"
          },
          {
            "name": "layout::flow/buttons/100",
            "value": 82653,
            "range": "± 14907",
            "unit": "ns/iter"
          },
          {
            "name": "layout::flow/buttons/500",
            "value": 407776,
            "range": "± 81194",
            "unit": "ns/iter"
          },
          {
            "name": "layout::table/rows/100",
            "value": 135437,
            "range": "± 24718",
            "unit": "ns/iter"
          },
          {
            "name": "layout::table/rows/10000",
            "value": 270752,
            "range": "± 72475",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/clear/1920x1080",
            "value": 568948,
            "range": "± 48484",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rect/1000",
            "value": 310122003,
            "range": "± 14936894",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rounded_rect/1000",
            "value": 316387994,
            "range": "± 30186549",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rect_with_opacity/1000",
            "value": 313829266,
            "range": "± 16206606",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/stroke_line/1000",
            "value": 8253473465,
            "range": "± 585310911",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_triangle/1000",
            "value": 284772284,
            "range": "± 11203621",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/1to1_nearest",
            "value": 29990987,
            "range": "± 3849909",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/1to1_smooth",
            "value": 24992672,
            "range": "± 755045",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/upscale_smooth",
            "value": 117077680,
            "range": "± 10724207",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/downscale_smooth",
            "value": 13628891,
            "range": "± 1433182",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/rounded_clip",
            "value": 25476884,
            "range": "± 2055294",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/1",
            "value": 52847212,
            "range": "± 4378177",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/1.5",
            "value": 120981823,
            "range": "± 8876146",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/2",
            "value": 213395463,
            "range": "± 9594713",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/word",
            "value": 503,
            "range": "± 67",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/sentence",
            "value": 13223,
            "range": "± 1233",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/paragraph",
            "value": 127969,
            "range": "± 17335",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/12",
            "value": 475784,
            "range": "± 78551",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/14",
            "value": 495097,
            "range": "± 77539",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/32",
            "value": 957783,
            "range": "± 142902",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cached_ascii/14",
            "value": 4328,
            "range": "± 599",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/full_screen_14px",
            "value": 12931177,
            "range": "± 1705147",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/12",
            "value": 146385,
            "range": "± 18410",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/24",
            "value": 331271,
            "range": "± 51846",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/48",
            "value": 531886,
            "range": "± 57468",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/line_3_series/100",
            "value": 13630455,
            "range": "± 893889",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/line_3_series/2000",
            "value": 18572214,
            "range": "± 1525554",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/bars_2x200",
            "value": 27614381,
            "range": "± 1695639",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/stacked_area_curved_2x500",
            "value": 42929599,
            "range": "± 1654427",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::table/frame/100",
            "value": 41352449,
            "range": "± 4452480",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::table/frame/10000",
            "value": 43266262,
            "range": "± 4101922",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::editor/textarea_2000_lines",
            "value": 90432484,
            "range": "± 10945066",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::editor/code_block_300_lines",
            "value": 49985575,
            "range": "± 4983828",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::dashboard/frame",
            "value": 20818939,
            "range": "± 1809975",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Aleksa Ristic",
            "username": "AleksaRistic216",
            "email": "32262570+AleksaRistic216@users.noreply.github.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "f7e6e57a0bd01320f20aff2d28e7c2c409bc35be",
          "message": "Merge pull request #9 from LimitlessSoft/develop\n\nPromote develop to master: GPU renderer, partial redraw, release binaries",
          "timestamp": "2026-12-23T11:27:17Z",
          "url": "https://github.com/LimitlessSoft/limitless-ui/commit/f7e6e57a0bd01320f20aff2d28e7c2c409bc35be"
        },
        "date": 1798152895069,
        "tool": "cargo",
        "benches": [
          {
            "name": "layout::stack/labels/100",
            "value": 112213,
            "range": "± 8223",
            "unit": "ns/iter"
          },
          {
            "name": "layout::stack/labels/1000",
            "value": 1250491,
            "range": "± 222496",
            "unit": "ns/iter"
          },
          {
            "name": "layout::stack/nested_depth5_fan4",
            "value": 484743,
            "range": "± 71611",
            "unit": "ns/iter"
          },
          {
            "name": "layout::grid/labels_10cols/500",
            "value": 632464,
            "range": "± 80479",
            "unit": "ns/iter"
          },
          {
            "name": "layout::grid/labels_20cols/2000",
            "value": 3237523,
            "range": "± 501020",
            "unit": "ns/iter"
          },
          {
            "name": "layout::flow/buttons/100",
            "value": 51706,
            "range": "± 2569",
            "unit": "ns/iter"
          },
          {
            "name": "layout::flow/buttons/500",
            "value": 275192,
            "range": "± 26217",
            "unit": "ns/iter"
          },
          {
            "name": "layout::table/rows/100",
            "value": 95838,
            "range": "± 9269",
            "unit": "ns/iter"
          },
          {
            "name": "layout::table/rows/10000",
            "value": 206369,
            "range": "± 20239",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/clear/1920x1080",
            "value": 444062,
            "range": "± 19753",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rect/1000",
            "value": 185817936,
            "range": "± 15757784",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rounded_rect/1000",
            "value": 185104540,
            "range": "± 12913810",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rect_with_opacity/1000",
            "value": 186978392,
            "range": "± 15457111",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/stroke_line/1000",
            "value": 72345800,
            "range": "± 8072945",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_triangle/1000",
            "value": 35547962,
            "range": "± 1579783",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/1to1_nearest",
            "value": 10359279,
            "range": "± 366239",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/1to1_smooth",
            "value": 13886337,
            "range": "± 563945",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/upscale_smooth",
            "value": 54481684,
            "range": "± 1021579",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/downscale_smooth",
            "value": 4618345,
            "range": "± 146209",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/rounded_clip",
            "value": 14254942,
            "range": "± 659927",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/1",
            "value": 37526148,
            "range": "± 2219004",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/1.5",
            "value": 84786006,
            "range": "± 3233571",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/2",
            "value": 148141281,
            "range": "± 6906430",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/word",
            "value": 379,
            "range": "± 53",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/sentence",
            "value": 6906,
            "range": "± 315",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/paragraph",
            "value": 70016,
            "range": "± 11382",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/12",
            "value": 327213,
            "range": "± 60676",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/14",
            "value": 361645,
            "range": "± 46883",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/32",
            "value": 699659,
            "range": "± 116432",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cached_ascii/14",
            "value": 3179,
            "range": "± 271",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/full_screen_14px",
            "value": 6560338,
            "range": "± 788823",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/12",
            "value": 81562,
            "range": "± 7493",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/24",
            "value": 158707,
            "range": "± 10140",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/48",
            "value": 260522,
            "range": "± 51582",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/line_3_series/100",
            "value": 2690668,
            "range": "± 49765",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/line_3_series/2000",
            "value": 7871480,
            "range": "± 267914",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/bars_2x200",
            "value": 12513055,
            "range": "± 458444",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/stacked_area_curved_2x500",
            "value": 19669065,
            "range": "± 1350492",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::table/frame/100",
            "value": 6746562,
            "range": "± 274055",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::table/frame/10000",
            "value": 6803703,
            "range": "± 352177",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::editor/textarea_2000_lines",
            "value": 44839672,
            "range": "± 2878070",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::editor/code_block_300_lines",
            "value": 13646767,
            "range": "± 853180",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::dashboard/frame",
            "value": 5755036,
            "range": "± 290405",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::dashboard/partial/unchanged",
            "value": 152798,
            "range": "± 6617",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::dashboard/partial/hover",
            "value": 326459,
            "range": "± 21704",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Aleksa Ristic",
            "username": "AleksaRistic216",
            "email": "32262570+AleksaRistic216@users.noreply.github.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "f7e6e57a0bd01320f20aff2d28e7c2c409bc35be",
          "message": "Merge pull request #9 from LimitlessSoft/develop\n\nPromote develop to master: GPU renderer, partial redraw, release binaries",
          "timestamp": "2026-12-23T11:27:17Z",
          "url": "https://github.com/LimitlessSoft/limitless-ui/commit/f7e6e57a0bd01320f20aff2d28e7c2c409bc35be"
        },
        "date": 1798194406887,
        "tool": "cargo",
        "benches": [
          {
            "name": "rendering::canvas/clear/1920x1080",
            "value": 382570,
            "range": "± 16063",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rect/1000",
            "value": 178146559,
            "range": "± 4781928",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rounded_rect/1000",
            "value": 176081408,
            "range": "± 10524352",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rect_with_opacity/1000",
            "value": 177132775,
            "range": "± 9327736",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/stroke_line/1000",
            "value": 71124153,
            "range": "± 4693391",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_triangle/1000",
            "value": 32791788,
            "range": "± 1178186",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/1to1_nearest",
            "value": 10514603,
            "range": "± 301116",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/1to1_smooth",
            "value": 13696743,
            "range": "± 459909",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/upscale_smooth",
            "value": 54662020,
            "range": "± 4045256",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/downscale_smooth",
            "value": 4582324,
            "range": "± 266156",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/rounded_clip",
            "value": 13781799,
            "range": "± 517450",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/1",
            "value": 36455474,
            "range": "± 759689",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/1.5",
            "value": 82636214,
            "range": "± 2110861",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/2",
            "value": 145079752,
            "range": "± 3587519",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/word",
            "value": 342,
            "range": "± 34",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/sentence",
            "value": 6892,
            "range": "± 847",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/paragraph",
            "value": 67921,
            "range": "± 5574",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/12",
            "value": 330301,
            "range": "± 30964",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/14",
            "value": 371475,
            "range": "± 50230",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/32",
            "value": 689568,
            "range": "± 77108",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cached_ascii/14",
            "value": 3095,
            "range": "± 201",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/full_screen_14px",
            "value": 6352922,
            "range": "± 498445",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/12",
            "value": 79828,
            "range": "± 6305",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/24",
            "value": 160395,
            "range": "± 14069",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/48",
            "value": 249003,
            "range": "± 18257",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/line_3_series/100",
            "value": 2734289,
            "range": "± 171548",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/line_3_series/2000",
            "value": 8249078,
            "range": "± 352978",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/bars_2x200",
            "value": 13467363,
            "range": "± 996167",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/stacked_area_curved_2x500",
            "value": 20387283,
            "range": "± 1361677",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::table/frame/100",
            "value": 7115838,
            "range": "± 393548",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::table/frame/10000",
            "value": 7076218,
            "range": "± 355875",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::editor/textarea_2000_lines",
            "value": 47083576,
            "range": "± 1546130",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::editor/code_block_300_lines",
            "value": 13691620,
            "range": "± 597943",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::dashboard/frame",
            "value": 6575079,
            "range": "± 791876",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::dashboard/partial/unchanged",
            "value": 152079,
            "range": "± 10785",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::dashboard/partial/hover",
            "value": 336457,
            "range": "± 17862",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Aleksa Ristic",
            "username": "AleksaRistic216",
            "email": "32262570+AleksaRistic216@users.noreply.github.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "8d15c27265b6c431544dc38da4d1f3d4a5a883d2",
          "message": "Merge pull request #24 from LimitlessSoft/develop\n\nRelease 0.3.1",
          "timestamp": "2026-12-25T17:36:40Z",
          "url": "https://github.com/LimitlessSoft/limitless-ui/commit/8d15c27265b6c431544dc38da4d1f3d4a5a883d2"
        },
        "date": 1798278155537,
        "tool": "cargo",
        "benches": [
          {
            "name": "layout::stack/labels/100",
            "value": 112184,
            "range": "± 6779",
            "unit": "ns/iter"
          },
          {
            "name": "layout::stack/labels/1000",
            "value": 1150563,
            "range": "± 52966",
            "unit": "ns/iter"
          },
          {
            "name": "layout::stack/nested_depth5_fan4",
            "value": 460751,
            "range": "± 35785",
            "unit": "ns/iter"
          },
          {
            "name": "layout::grid/labels_10cols/500",
            "value": 608672,
            "range": "± 43392",
            "unit": "ns/iter"
          },
          {
            "name": "layout::grid/labels_20cols/2000",
            "value": 2881537,
            "range": "± 231160",
            "unit": "ns/iter"
          },
          {
            "name": "layout::flow/buttons/100",
            "value": 49390,
            "range": "± 3338",
            "unit": "ns/iter"
          },
          {
            "name": "layout::flow/buttons/500",
            "value": 274043,
            "range": "± 37025",
            "unit": "ns/iter"
          },
          {
            "name": "layout::table/rows/100",
            "value": 94896,
            "range": "± 10719",
            "unit": "ns/iter"
          },
          {
            "name": "layout::table/rows/10000",
            "value": 186668,
            "range": "± 10681",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/clear/1920x1080",
            "value": 415627,
            "range": "± 45364",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rect/1000",
            "value": 192569028,
            "range": "± 14662408",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rounded_rect/1000",
            "value": 194906157,
            "range": "± 15116588",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rect_with_opacity/1000",
            "value": 197150377,
            "range": "± 14138975",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/stroke_line/1000",
            "value": 76818974,
            "range": "± 8265826",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_triangle/1000",
            "value": 34948046,
            "range": "± 1853963",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/1to1_nearest",
            "value": 11189721,
            "range": "± 1054143",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/1to1_smooth",
            "value": 14628623,
            "range": "± 2149566",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/upscale_smooth",
            "value": 62677111,
            "range": "± 8693338",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/downscale_smooth",
            "value": 4602822,
            "range": "± 247357",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/rounded_clip",
            "value": 14392812,
            "range": "± 1491885",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/1",
            "value": 41894440,
            "range": "± 3301385",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/1.5",
            "value": 92923450,
            "range": "± 10110660",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/2",
            "value": 159485921,
            "range": "± 7525157",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/word",
            "value": 317,
            "range": "± 26",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/sentence",
            "value": 6168,
            "range": "± 313",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/paragraph",
            "value": 61088,
            "range": "± 7598",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/12",
            "value": 303202,
            "range": "± 28905",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/14",
            "value": 336994,
            "range": "± 20595",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/32",
            "value": 642248,
            "range": "± 78888",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cached_ascii/14",
            "value": 2920,
            "range": "± 446",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/full_screen_14px",
            "value": 6237601,
            "range": "± 498271",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/12",
            "value": 75552,
            "range": "± 4191",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/24",
            "value": 150098,
            "range": "± 16786",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/48",
            "value": 234683,
            "range": "± 41823",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/line_3_series/100",
            "value": 3137325,
            "range": "± 216190",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/line_3_series/2000",
            "value": 8111914,
            "range": "± 1326578",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/bars_2x200",
            "value": 13812450,
            "range": "± 721347",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/stacked_area_curved_2x500",
            "value": 20313809,
            "range": "± 670614",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::table/frame/100",
            "value": 6643655,
            "range": "± 465238",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::table/frame/10000",
            "value": 6966347,
            "range": "± 187494",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::editor/textarea_2000_lines",
            "value": 45658463,
            "range": "± 2314674",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::editor/code_block_300_lines",
            "value": 13742652,
            "range": "± 327478",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::dashboard/frame",
            "value": 5813498,
            "range": "± 249423",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::dashboard/partial/unchanged",
            "value": 149679,
            "range": "± 5290",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::dashboard/partial/hover",
            "value": 367683,
            "range": "± 41537",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Aleksa Ristic",
            "username": "AleksaRistic216",
            "email": "32262570+AleksaRistic216@users.noreply.github.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "00d0c66d9455bf8714f18220adcb4bf873acc85e",
          "message": "Merge pull request #28 from LimitlessSoft/develop\n\nCI: tests first, and caches that pull requests can use",
          "timestamp": "2026-12-26T13:08:48Z",
          "url": "https://github.com/LimitlessSoft/limitless-ui/commit/00d0c66d9455bf8714f18220adcb4bf873acc85e"
        },
        "date": 1798365976943,
        "tool": "cargo",
        "benches": [
          {
            "name": "layout::stack/labels/100",
            "value": 125344,
            "range": "± 17163",
            "unit": "ns/iter"
          },
          {
            "name": "layout::stack/labels/1000",
            "value": 1230466,
            "range": "± 233838",
            "unit": "ns/iter"
          },
          {
            "name": "layout::stack/nested_depth5_fan4",
            "value": 482194,
            "range": "± 82664",
            "unit": "ns/iter"
          },
          {
            "name": "layout::grid/labels_10cols/500",
            "value": 650346,
            "range": "± 81021",
            "unit": "ns/iter"
          },
          {
            "name": "layout::grid/labels_20cols/2000",
            "value": 3093027,
            "range": "± 339198",
            "unit": "ns/iter"
          },
          {
            "name": "layout::flow/buttons/100",
            "value": 53237,
            "range": "± 2171",
            "unit": "ns/iter"
          },
          {
            "name": "layout::flow/buttons/500",
            "value": 284160,
            "range": "± 19868",
            "unit": "ns/iter"
          },
          {
            "name": "layout::table/rows/100",
            "value": 98463,
            "range": "± 10849",
            "unit": "ns/iter"
          },
          {
            "name": "layout::table/rows/10000",
            "value": 199086,
            "range": "± 22740",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/clear/1920x1080",
            "value": 390616,
            "range": "± 8076",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rect/1000",
            "value": 172237693,
            "range": "± 6515399",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rounded_rect/1000",
            "value": 178831601,
            "range": "± 3897054",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rect_with_opacity/1000",
            "value": 177999924,
            "range": "± 6196567",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/stroke_line/1000",
            "value": 67360073,
            "range": "± 2756210",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_triangle/1000",
            "value": 31714576,
            "range": "± 897402",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/1to1_nearest",
            "value": 10292842,
            "range": "± 719032",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/1to1_smooth",
            "value": 13592099,
            "range": "± 883502",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/upscale_smooth",
            "value": 55282980,
            "range": "± 3594907",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/downscale_smooth",
            "value": 4545797,
            "range": "± 137563",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/rounded_clip",
            "value": 14243343,
            "range": "± 514709",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/1",
            "value": 36137361,
            "range": "± 4285472",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/1.5",
            "value": 82961643,
            "range": "± 1913322",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/2",
            "value": 145619864,
            "range": "± 6684632",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/word",
            "value": 347,
            "range": "± 33",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/sentence",
            "value": 6646,
            "range": "± 747",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/paragraph",
            "value": 68380,
            "range": "± 10478",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/12",
            "value": 308379,
            "range": "± 38878",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/14",
            "value": 342816,
            "range": "± 39301",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/32",
            "value": 671505,
            "range": "± 61412",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cached_ascii/14",
            "value": 3018,
            "range": "± 207",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/full_screen_14px",
            "value": 6273254,
            "range": "± 386351",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/12",
            "value": 84852,
            "range": "± 14289",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/24",
            "value": 167022,
            "range": "± 4871",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/48",
            "value": 259912,
            "range": "± 51032",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/line_3_series/100",
            "value": 2741184,
            "range": "± 204605",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/line_3_series/2000",
            "value": 7864744,
            "range": "± 1029029",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/bars_2x200",
            "value": 14268464,
            "range": "± 2497949",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/stacked_area_curved_2x500",
            "value": 21764249,
            "range": "± 1061331",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::table/frame/100",
            "value": 7002766,
            "range": "± 199660",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::table/frame/10000",
            "value": 7043860,
            "range": "± 532012",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::editor/textarea_2000_lines",
            "value": 46940756,
            "range": "± 2009137",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::editor/code_block_300_lines",
            "value": 15203824,
            "range": "± 1246611",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::dashboard/frame",
            "value": 5579409,
            "range": "± 220030",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::dashboard/partial/unchanged",
            "value": 152199,
            "range": "± 6239",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::dashboard/partial/hover",
            "value": 331502,
            "range": "± 23599",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Aleksa Ristic",
            "username": "AleksaRistic216",
            "email": "32262570+AleksaRistic216@users.noreply.github.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "00d0c66d9455bf8714f18220adcb4bf873acc85e",
          "message": "Merge pull request #28 from LimitlessSoft/develop\n\nCI: tests first, and caches that pull requests can use",
          "timestamp": "2026-12-26T13:08:48Z",
          "url": "https://github.com/LimitlessSoft/limitless-ui/commit/00d0c66d9455bf8714f18220adcb4bf873acc85e"
        },
        "date": 1798456027307,
        "tool": "cargo",
        "benches": [
          {
            "name": "rendering::canvas/clear/1920x1080",
            "value": 491831,
            "range": "± 48194",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rect/1000",
            "value": 235505709,
            "range": "± 29977642",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rounded_rect/1000",
            "value": 223459751,
            "range": "± 24635768",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rect_with_opacity/1000",
            "value": 239229523,
            "range": "± 20853133",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/stroke_line/1000",
            "value": 95345499,
            "range": "± 10334471",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_triangle/1000",
            "value": 41232717,
            "range": "± 3349133",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/1to1_nearest",
            "value": 11561995,
            "range": "± 699345",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/1to1_smooth",
            "value": 16599114,
            "range": "± 1525432",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/upscale_smooth",
            "value": 64640456,
            "range": "± 4756917",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/downscale_smooth",
            "value": 5890217,
            "range": "± 1015706",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/rounded_clip",
            "value": 18320906,
            "range": "± 2309301",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/1",
            "value": 44867871,
            "range": "± 2518359",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/1.5",
            "value": 94362562,
            "range": "± 9795751",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/2",
            "value": 175566743,
            "range": "± 12717813",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/word",
            "value": 411,
            "range": "± 102",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/sentence",
            "value": 8286,
            "range": "± 2252",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/paragraph",
            "value": 86247,
            "range": "± 21353",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/12",
            "value": 395242,
            "range": "± 60108",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/14",
            "value": 456970,
            "range": "± 106436",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/32",
            "value": 836991,
            "range": "± 147683",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cached_ascii/14",
            "value": 3500,
            "range": "± 323",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/full_screen_14px",
            "value": 8061414,
            "range": "± 1596902",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/12",
            "value": 97417,
            "range": "± 22306",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/24",
            "value": 185868,
            "range": "± 21338",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/48",
            "value": 277839,
            "range": "± 25056",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/line_3_series/100",
            "value": 3921117,
            "range": "± 526359",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/line_3_series/2000",
            "value": 10943379,
            "range": "± 1563277",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/bars_2x200",
            "value": 19275774,
            "range": "± 2176818",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/stacked_area_curved_2x500",
            "value": 27686106,
            "range": "± 4699137",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::table/frame/100",
            "value": 9514766,
            "range": "± 1565397",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::table/frame/10000",
            "value": 8310217,
            "range": "± 998473",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::editor/textarea_2000_lines",
            "value": 60128455,
            "range": "± 8162515",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::editor/code_block_300_lines",
            "value": 16893449,
            "range": "± 2573753",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::dashboard/frame",
            "value": 7518322,
            "range": "± 932048",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::dashboard/partial/unchanged",
            "value": 192944,
            "range": "± 15858",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::dashboard/partial/hover",
            "value": 396651,
            "range": "± 25451",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Aleksa Ristic",
            "username": "AleksaRistic216",
            "email": "32262570+AleksaRistic216@users.noreply.github.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "00d0c66d9455bf8714f18220adcb4bf873acc85e",
          "message": "Merge pull request #28 from LimitlessSoft/develop\n\nCI: tests first, and caches that pull requests can use",
          "timestamp": "2026-12-26T13:08:48Z",
          "url": "https://github.com/LimitlessSoft/limitless-ui/commit/00d0c66d9455bf8714f18220adcb4bf873acc85e"
        },
        "date": 1798541109436,
        "tool": "cargo",
        "benches": [
          {
            "name": "rendering::canvas/clear/1920x1080",
            "value": 565387,
            "range": "± 72518",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rect/1000",
            "value": 260964743,
            "range": "± 21248402",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rounded_rect/1000",
            "value": 254806060,
            "range": "± 22380312",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rect_with_opacity/1000",
            "value": 234998120,
            "range": "± 23730790",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/stroke_line/1000",
            "value": 97121861,
            "range": "± 10013750",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_triangle/1000",
            "value": 44740906,
            "range": "± 7725287",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/1to1_nearest",
            "value": 12855488,
            "range": "± 1928467",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/1to1_smooth",
            "value": 16070138,
            "range": "± 2402592",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/upscale_smooth",
            "value": 68784526,
            "range": "± 9899279",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/downscale_smooth",
            "value": 6140817,
            "range": "± 618391",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/rounded_clip",
            "value": 16425839,
            "range": "± 2349629",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/1",
            "value": 41955114,
            "range": "± 2696409",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/1.5",
            "value": 112754268,
            "range": "± 12220634",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/2",
            "value": 204808449,
            "range": "± 18839409",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/word",
            "value": 475,
            "range": "± 98",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/sentence",
            "value": 9808,
            "range": "± 2867",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/paragraph",
            "value": 84270,
            "range": "± 17784",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/12",
            "value": 428389,
            "range": "± 77717",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/14",
            "value": 426746,
            "range": "± 83711",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/32",
            "value": 799269,
            "range": "± 126282",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cached_ascii/14",
            "value": 3830,
            "range": "± 728",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/full_screen_14px",
            "value": 7542425,
            "range": "± 1790891",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/12",
            "value": 101870,
            "range": "± 19669",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/24",
            "value": 190244,
            "range": "± 34252",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/48",
            "value": 310067,
            "range": "± 77340",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/line_3_series/100",
            "value": 4440260,
            "range": "± 540475",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/line_3_series/2000",
            "value": 10198724,
            "range": "± 558792",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/bars_2x200",
            "value": 23174529,
            "range": "± 2647111",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/stacked_area_curved_2x500",
            "value": 29192397,
            "range": "± 4101531",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::table/frame/100",
            "value": 9998411,
            "range": "± 1232587",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::table/frame/10000",
            "value": 10541151,
            "range": "± 1106320",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::editor/textarea_2000_lines",
            "value": 66085553,
            "range": "± 9214847",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::editor/code_block_300_lines",
            "value": 19539116,
            "range": "± 2478246",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::dashboard/frame",
            "value": 8035621,
            "range": "± 756625",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::dashboard/partial/unchanged",
            "value": 217902,
            "range": "± 26404",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::dashboard/partial/hover",
            "value": 508327,
            "range": "± 99670",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Aleksa Ristic",
            "username": "AleksaRistic216",
            "email": "32262570+AleksaRistic216@users.noreply.github.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "3547ecee32cb960c4d48d74c4d39ca10c2ddf691",
          "message": "Merge pull request #34 from LimitlessSoft/develop\n\nRelease 0.6.0",
          "timestamp": "2026-12-29T21:37:22Z",
          "url": "https://github.com/LimitlessSoft/limitless-ui/commit/3547ecee32cb960c4d48d74c4d39ca10c2ddf691"
        },
        "date": 1798626905672,
        "tool": "cargo",
        "benches": [
          {
            "name": "rendering::canvas/clear/1920x1080",
            "value": 524704,
            "range": "± 43304",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rect/1000",
            "value": 272564800,
            "range": "± 26827003",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rounded_rect/1000",
            "value": 255753951,
            "range": "± 35403331",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rect_with_opacity/1000",
            "value": 269582985,
            "range": "± 20253405",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/stroke_line/1000",
            "value": 100026653,
            "range": "± 7902763",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_triangle/1000",
            "value": 47929711,
            "range": "± 5792649",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/1to1_nearest",
            "value": 14444788,
            "range": "± 3103225",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/1to1_smooth",
            "value": 18498807,
            "range": "± 1693310",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/upscale_smooth",
            "value": 74425509,
            "range": "± 6619992",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/downscale_smooth",
            "value": 6449410,
            "range": "± 666053",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/rounded_clip",
            "value": 18995198,
            "range": "± 5055458",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/1",
            "value": 48273926,
            "range": "± 2700736",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/1.5",
            "value": 109531709,
            "range": "± 7951571",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/2",
            "value": 187611444,
            "range": "± 10492210",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/word",
            "value": 450,
            "range": "± 51",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/sentence",
            "value": 9081,
            "range": "± 1377",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/paragraph",
            "value": 91358,
            "range": "± 13062",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/12",
            "value": 381122,
            "range": "± 38955",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/14",
            "value": 433006,
            "range": "± 50842",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/32",
            "value": 898984,
            "range": "± 137732",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cached_ascii/14",
            "value": 3998,
            "range": "± 692",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/full_screen_14px",
            "value": 8000719,
            "range": "± 1234489",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/12",
            "value": 95658,
            "range": "± 20145",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/24",
            "value": 183247,
            "range": "± 30791",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/48",
            "value": 274268,
            "range": "± 56762",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/line_3_series/100",
            "value": 4609525,
            "range": "± 623309",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/line_3_series/2000",
            "value": 11062208,
            "range": "± 1406115",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/bars_2x200",
            "value": 23564504,
            "range": "± 2667763",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::chart/stacked_area_curved_2x500",
            "value": 27737846,
            "range": "± 2496863",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::table/frame/100",
            "value": 9905033,
            "range": "± 890087",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::table/frame/10000",
            "value": 9379351,
            "range": "± 1180406",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::editor/textarea_2000_lines",
            "value": 68281116,
            "range": "± 5806030",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::editor/code_block_300_lines",
            "value": 18954054,
            "range": "± 2734849",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::dashboard/frame",
            "value": 8202500,
            "range": "± 1270361",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::dashboard/partial/unchanged",
            "value": 208366,
            "range": "± 24850",
            "unit": "ns/iter"
          },
          {
            "name": "widgets::dashboard/partial/hover",
            "value": 453359,
            "range": "± 70472",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Aleksa Ristic",
            "username": "AleksaRistic216",
            "email": "32262570+AleksaRistic216@users.noreply.github.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "3547ecee32cb960c4d48d74c4d39ca10c2ddf691",
          "message": "Merge pull request #34 from LimitlessSoft/develop\n\nRelease 0.6.0",
          "timestamp": "2026-12-29T21:37:22Z",
          "url": "https://github.com/LimitlessSoft/limitless-ui/commit/3547ecee32cb960c4d48d74c4d39ca10c2ddf691"
        },
        "date": 1798713125513,
        "tool": "cargo",
        "benches": [
          {
            "name": "rendering::canvas/clear/1920x1080",
            "value": 438454,
            "range": "± 9776",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rect/1000",
            "value": 228313607,
            "range": "± 17676498",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rounded_rect/1000",
            "value": 227463211,
            "range": "± 22051004",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rect_with_opacity/1000",
            "value": 223040698,
            "range": "± 27868846",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/stroke_line/1000",
            "value": 84910302,
            "range": "± 5136877",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_triangle/1000",
            "value": 41801689,
            "range": "± 2460494",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/1to1_nearest",
            "value": 13524251,
            "range": "± 2433679",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/1to1_smooth",
            "value": 16616251,
            "range": "± 753832",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/upscale_smooth",
            "value": 72736045,
            "range": "± 8762945",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/downscale_smooth",
            "value": 5886186,
            "range": "± 1148624",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/rounded_clip",
            "value": 16740020,
            "range": "± 1272217",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/1",
            "value": 47900432,
            "range": "± 4460486",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/1.5",
            "value": 109416063,
            "range": "± 11030554",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/2",
            "value": 171105749,
            "range": "± 13393204",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/word",
            "value": 476,
            "range": "± 96",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/sentence",
            "value": 8831,
            "range": "± 1700",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/paragraph",
            "value": 85772,
            "range": "± 10765",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/12",
            "value": 397758,
            "range": "± 124084",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/14",
            "value": 445145,
            "range": "± 112187",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/32",
            "value": 815197,
            "range": "± 174392",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cached_ascii/14",
            "value": 4054,
            "range": "± 845",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/full_screen_14px",
            "value": 6924255,
            "range": "± 1084092",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/12",
            "value": 89988,
            "range": "± 18687",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/24",
            "value": 167875,
            "range": "± 30827",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/48",
            "value": 259871,
            "range": "± 51044",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Aleksa Ristic",
            "username": "AleksaRistic216",
            "email": "32262570+AleksaRistic216@users.noreply.github.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "3547ecee32cb960c4d48d74c4d39ca10c2ddf691",
          "message": "Merge pull request #34 from LimitlessSoft/develop\n\nRelease 0.6.0",
          "timestamp": "2026-12-29T21:37:22Z",
          "url": "https://github.com/LimitlessSoft/limitless-ui/commit/3547ecee32cb960c4d48d74c4d39ca10c2ddf691"
        },
        "date": 1798803183328,
        "tool": "cargo",
        "benches": [
          {
            "name": "rendering::canvas/clear/1920x1080",
            "value": 405415,
            "range": "± 16120",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rect/1000",
            "value": 189026738,
            "range": "± 4019007",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rounded_rect/1000",
            "value": 187645275,
            "range": "± 4075480",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rect_with_opacity/1000",
            "value": 194796505,
            "range": "± 9962351",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/stroke_line/1000",
            "value": 76168828,
            "range": "± 3209064",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_triangle/1000",
            "value": 35620448,
            "range": "± 5282647",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/1to1_nearest",
            "value": 10850575,
            "range": "± 1206528",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/1to1_smooth",
            "value": 14783804,
            "range": "± 694923",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/upscale_smooth",
            "value": 57979188,
            "range": "± 4768400",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/downscale_smooth",
            "value": 4630249,
            "range": "± 161931",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/rounded_clip",
            "value": 14649726,
            "range": "± 884127",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/1",
            "value": 39082645,
            "range": "± 2009265",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/1.5",
            "value": 84922654,
            "range": "± 3376868",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/2",
            "value": 149034263,
            "range": "± 4019561",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/word",
            "value": 383,
            "range": "± 67",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/sentence",
            "value": 7535,
            "range": "± 1125",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/paragraph",
            "value": 78948,
            "range": "± 14229",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/12",
            "value": 364269,
            "range": "± 77680",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/14",
            "value": 408745,
            "range": "± 63818",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/32",
            "value": 825897,
            "range": "± 172259",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cached_ascii/14",
            "value": 3162,
            "range": "± 127",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/full_screen_14px",
            "value": 6206054,
            "range": "± 1070393",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/12",
            "value": 85899,
            "range": "± 23582",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/24",
            "value": 162221,
            "range": "± 41761",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/48",
            "value": 227936,
            "range": "± 19057",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Aleksa Ristic",
            "username": "AleksaRistic216",
            "email": "32262570+AleksaRistic216@users.noreply.github.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "25596fe228b947a0745d3b68ed2f0436bd92c760",
          "message": "Merge pull request #38 from LimitlessSoft/develop\n\nRelease 0.7.0",
          "timestamp": "2027-01-01T17:01:59Z",
          "url": "https://github.com/LimitlessSoft/limitless-ui/commit/25596fe228b947a0745d3b68ed2f0436bd92c760"
        },
        "date": 1798884634185,
        "tool": "cargo",
        "benches": [
          {
            "name": "rendering::canvas/clear/1920x1080",
            "value": 418536,
            "range": "± 33928",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rect/1000",
            "value": 202247676,
            "range": "± 15982904",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rounded_rect/1000",
            "value": 193848982,
            "range": "± 7254188",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_rect_with_opacity/1000",
            "value": 197766268,
            "range": "± 18477951",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/stroke_line/1000",
            "value": 77585712,
            "range": "± 3309011",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/fill_triangle/1000",
            "value": 36221096,
            "range": "± 2879116",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/stroke_polyline/1000",
            "value": 3262164,
            "range": "± 235355",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/dashed_border/20",
            "value": 3597119,
            "range": "± 395997",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/shadow_card/20",
            "value": 3940059,
            "range": "± 307782",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::canvas/shadow_popup/20",
            "value": 8286561,
            "range": "± 351103",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/1to1_nearest",
            "value": 11891229,
            "range": "± 1097922",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/1to1_smooth",
            "value": 15679023,
            "range": "± 1074287",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/upscale_smooth",
            "value": 61990905,
            "range": "± 5907010",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/downscale_smooth",
            "value": 4915310,
            "range": "± 84588",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::draw_image/rounded_clip",
            "value": 17130657,
            "range": "± 1245869",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/1",
            "value": 39245977,
            "range": "± 1231885",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/1.5",
            "value": 92854556,
            "range": "± 5493802",
            "unit": "ns/iter"
          },
          {
            "name": "rendering::scale/rounded_rects_200/2",
            "value": 162612648,
            "range": "± 11821639",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/word",
            "value": 52,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/sentence",
            "value": 417,
            "range": "± 30",
            "unit": "ns/iter"
          },
          {
            "name": "text::measure/paragraph",
            "value": 3473,
            "range": "± 549",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/12",
            "value": 331158,
            "range": "± 47856",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/14",
            "value": 357471,
            "range": "± 17494",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cold_ascii/32",
            "value": 693958,
            "range": "± 67119",
            "unit": "ns/iter"
          },
          {
            "name": "text::glyph/cached_ascii/14",
            "value": 3192,
            "range": "± 164",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/full_screen_14px",
            "value": 5811391,
            "range": "± 427792",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/12",
            "value": 72432,
            "range": "± 5011",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/24",
            "value": 139930,
            "range": "± 16814",
            "unit": "ns/iter"
          },
          {
            "name": "text::draw_text/one_line/48",
            "value": 222276,
            "range": "± 29048",
            "unit": "ns/iter"
          }
        ]
      }
    ]
  }
}