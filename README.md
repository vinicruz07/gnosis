# Gnosis 🧠

> **Gnosis** é uma re-implementação (recomp) moderna, ultrarrápida e local-first do **Obsidian**, com **Core 100% em Safe Rust** e **Interface Gráfica (UI) em C++ (SDL3 + RmlUi)** via ponte segura `cxx`.

---

## 🎯 Motivação & Visão

O Obsidian revolucionou o gerenciamento de conhecimento pessoal (PKM) com seu modelo de arquivos locais em Markdown e links bidirecionais. No entanto, por ser baseado em Electron, sofre com:
- Alto consumo de memória RAM (frequentemente >500MB–1GB);
- Tempo de inicialização perceptível em vaults com milhares de notas;
- Gargalos em operações intensivas de busca textual e renderização de grafos grandes.

O **Gnosis** recria essa experiência com foco em:
- 🛡️ **Core 100% Safe Rust**: Toda a lógica de domínio, VFS, parser, grafo, criptografia E2EE/CRDT e sandbox de plugins roda em Rust seguro (`#![forbid(unsafe_code)]`, zero `unwrap()`/`panic!`).
- 🎨 **UI Nativa em C++ (SDL3 + RmlUi)**: Apenas a camada visual reside em C++, com licenças 100% permissivas (zlib/MIT), temas CSS nativos (`.rcss`), `CustomViewport` 2D/3D e fallback automático para CPU em hardware legado (2015-).
- ⚡ **Performance Nativa**: Inicialização instantânea (<100ms) e consumo mínimo de memória (~35–45MB).
- 📁 **100% Local-First & Compatível**: Abre e manipula vaults/grimórios do Obsidian existentes sem necessidade de migração.
- 🔗 **Sintaxe Completa**: Suporte nativo a `[[wikilinks]]`, aliases, embeds `![[anexos]]`, frontmatter YAML, tags e JSON Canvas (`.canvas` / `.membrana`).
- 🕸️ **Grafo Bidirecional Rápido**: Indexação e física 2D multithreaded com Auto-Sleep (0% CPU em repouso).
- 🧩 **Extensibilidade**: Sistema de plugins desacoplado (temas, abas especiais RmlUi e viewports 2D/3D).

---

## 🏗️ Estrutura do Workspace (Core Safe Rust + UI C++)

O projeto separa estritamente o **Núcleo em Safe Rust** (`crates/`) da **Camada Visual em C++** (`ui-cpp/`):

```text
gnosis/
├── Cargo.toml                  # Workspace root manifest (Safe Rust)
├── .gitignore                  # Regras de ignore (Rust, C++, IDEs e rascunhos)
├── README.md                   # Documentação do projeto
├── crates/                     # [CORE 100% SAFE RUST]
│   ├── gnosis-core/            # VFS, VaultPath, NoteBuffer (Ropey), VaultIndex e Canvas
│   ├── gnosis-markdown/        # Parser Markdown, AST, Wikilinks, Frontmatter e MathEngine
│   ├── gnosis-graph/           # Grafo petgraph, backlinks, física 2D e subgrafos
│   ├── gnosis-fs-native/       # I/O atômico em disco, Portable/Mobile, watcher e lixeira
│   ├── gnosis-fs-web/          # VFS WebAssembly (OPFS/IndexedDB) e PWA
│   ├── gnosis-sync/            # Sincronização P2P, Merkle Tree, E2EE, CRDT Yrs e QR Code
│   ├── gnosis-plugins/         # Manifesto, EventBus, Sandbox e registro de UI
│   ├── gnosis-engine/          # [Migração] Controladores headless puros (sem dependência de UI)
│   ├── gnosis-ffi/             # [Migração] Ponte segura cxx (#[cxx::bridge]) Rust ↔ C++
│   └── gnosis-app/             # Shell Slint atual (em transição para ui-cpp)
├── ui-cpp/                     # [SOMENTE UI EM C++] SDL3 + RmlUi + CustomViewport
├── web/                        # Empacotamento PWA offline-first
└── docs/                       # Especificações e documentos de design
```

### Detalhes das Crates

| Crate | Responsabilidade |
|---|---|
| `gnosis-core` | Gerenciamento do ciclo de vida de Vaults locais, scanner de diretórios, detecção de mudanças em tempo real via `notify` e persistência de cache. |
| `gnosis-markdown` | Parser de Markdown, extração de metadados, suporte a sintaxe do Obsidian (`[[wikilinks]]`, tags `#tag`, callouts `[!NOTE]`, blocos e embeds). |
| `gnosis-graph` | Modelagem matemática de nós e arestas bidirecionais via `petgraph`, cálculo de backlinks, nós órfãos e layout de grafo. |
| `gnosis-plugins` | Sistema de plugins desacoplado, manifesto de extensões e barramento de eventos. |
| `gnosis-app` | Binário principal unindo as crates, orquestração e interface de usuário. |

---

## 🚀 Como Executar

### Pré-requisitos
- [Rust toolchain](https://rustup.rs/) (versão estável 1.75+ recomendada)

### Compilando e Executando
Para rodar a aplicação em modo de desenvolvimento:

```bash
cargo run -p gnosis-app
```

Para compilar em modo release com otimizações máximas:

```bash
cargo build --release -p gnosis-app
```

---

## 🗺️ Roadmap de Desenvolvimento

- [x] Estrutura inicial do workspace Rust modular.
- [x] Configuração do `.gitignore` com exclusão de notas de discussão locais.
- [ ] Implementação do leitor e scanner de Vaults em `gnosis-core`.
- [ ] Parser completo de Wikilinks e extração de Frontmatter em `gnosis-markdown`.
- [ ] Algoritmo de indexação de Backlinks e Grafo em `gnosis-graph`.
- [ ] Definição e prototipagem da camada de interface gráfica.
- [ ] Integração de busca full-text ultra-rápida.
- [ ] Suporte a plugins e temas customizados.

---

## 📄 Licença
Distribuído sob licença MIT ou Apache-2.0.
