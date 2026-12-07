# ABAP source grammar

The generated parser, external comment scanner, Tree-sitter header, and MIT license are verbatim from revision `14db66a2f6c45b1992d5e252148a7d5a05724d86`. The Cargo manifest, build script, and Rust binding adapt the pinned ABI 15 sources to the ProjectAtlas native build. [Upstream source and license](https://github.com/zooloo303/tree-sitter-abap/tree/14db66a2f6c45b1992d5e252148a7d5a05724d86)

| Upstream input | SHA-256 |
| --- | --- |
| `LICENSE` | `75834a75ef078ab7599a27be9d0bb0aff49386b7a97ea4f91f2698d2897d3959` |
| `src/parser.c` | `9a0a63e49ad1d51f22ff77aab77736fb715f9fb844e032f5b32ad0245a78219b` |
| `src/scanner.c` | `521500b65097deab41f8a29e387296e245f9ffa1167ad593105b8a75b454a087` |
| `src/tree_sitter/parser.h` | `180b893c8734778fd32f372dfbc27bd6ad1cd2221f26150b31256ff6716320d2` |
| `LICENSE-TREE-SITTER` | `5f9cf9fb6acb1972b35ae29119ce563bb60ec097656bc4b69b9bac2d04c7a147` |

The header matches Tree-sitter v0.25.10's parser header byte for byte. `LICENSE-TREE-SITTER` preserves its upstream attribution. The grammar identifies outline structure and accepts many statements as generic tokens. Compiler validity and call resolution require separate evidence. [Tree-sitter v0.25.10 license](https://github.com/tree-sitter/tree-sitter/blob/v0.25.10/LICENSE)
