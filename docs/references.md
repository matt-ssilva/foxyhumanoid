# foxyhumanoid — material de referência (fase 2.2)

O que estudar, o que tirar de cada fonte e as restrições de licença. Regra: o foxyhumanoid é
GPL-3.0; **código de projeto GPL-2.0-only não pode ser copiado para cá** (as duas licenças não se
combinam), só ideias. Nada proprietário entra no repositório (`docs/asset-policy.md`).

v1, 2026-12-03. Convenção: [V] lido na fonte; [I] inferência; [?] não verificado.

---

## 1. A pesquisa que o Matt trouxe (Google, modo IA, 2026-12-02)

A resposta lista projetos e documentos. O que cada um vale para nós:

| Citado | O que é de fato | Serve para | Nota |
|---|---|---|---|
| **XCL** (github.com/xcl-dev/xcl) | camada de compatibilidade de Xbox Series para Windows, em Rust: roda o código do console nativo e troca as bibliotecas do sistema [V] | comparar soluções de tradução de shaders RDNA 2, tiling e HLE | **GPL-2.0-only: só ideias, nenhum código.** O fork `theaustinayers/xcl` relata ~5 fps na build 16 (2026-11-26) [V] |
| XWine1 / SlimEra | DLLs do sistema do Xbox One (ERA) em Win32 | ideias de HLE | outra geração; pouco do nosso gargalo |
| WinDurango | títulos Durango/UWP (Xbox One) | carregamento de pacotes | outra geração |
| Mesa ACO | compilador de shaders **para** a ISA da AMD | entender a semântica de instruções RDNA 2 | direção oposta à nossa (nós saímos da ISA AMD); não é um modelo de tradutor |
| DXVK | D3D9–11 sobre Vulkan | cache de estado, compilação de pipelines | lições gerais |
| Docs públicas do GDK | runtime, DirectStorage, APIs comuns a PC e console | HLE | só a parte pública |
| ISA RDNA 2 e GCN da AMD | o manual das instruções que o tradutor lê | tradutor e Ideia E | ver §3 |
| Gestão de heaps / Resizable BAR | a memória é unificada no console e dividida no PC | o nosso maior custo de barramento | virou P1/P2 em `gaps.md` |

---

## 2. Projetos próximos (para estudar a fundo)

| Projeto | Licença | O que tirar |
|---|---|---|
| foxhound (upstream, readmet3xt-lab) | GPL-3.0 | a base; acompanhar o que eles medirem no 4070 SUPER |
| fxceless / victory-fork | GPL-3.0 | já creditado no código (`cores.rs`); a lição de build (LTO "fat" + `codegen-units=1`) veio de lá |
| **vkd3d-proton** (D3D12 sobre Vulkan) | LGPL-2.1 | como uma camada madura gerencia heaps de descritores no limite de ~1.000.000 da NVIDIA, e o caminho `VK_EXT_descriptor_heap` (adotado em maio de 2026) [V]. Referência se um dia o C3 bater no D3D12 |
| Xenia (emulador de Xbox 360, backend D3D12) | BSD | cópia da memória do convidado na GPU acompanhada por página, como as nossas cópias; tradução de shaders do Xenos [I: detalhes não conferidos nesta sessão] |
| XenosRecomp (hedge-dev) | [?] | traduz shaders de Xbox 360 para HLSL e compila com o DXC para DXIL e SPIR-V [V]: o caminho alternativo ao nosso bitcode direto |

---

## 3. Documentos técnicos

| Documento | Para quê |
|---|---|
| AMD, *"RDNA 2" Instruction Set Architecture Reference Guide* (GPUOpen, 2020) e as especificações em XML legíveis por máquina | semântica exata de cada instrução que o tradutor emite em DXIL |
| Microsoft, especificação das GPU upload heaps (DirectX-Specs) | requisitos: Resizable BAR ligado e, na versão final, Windows 11 build 26080 ou mais nova [V]. Bloqueia `VICTORY_WINDOWS_BAR_MB`, `VICTORY_WC_BAR` e `VICTORY_SEND_BAR` no Windows 10 |
| NVIDIA, *Optimizing DX12 Resource Uploads to the GPU Using CPU-Visible VRAM* | quando vale escrever direto na VRAM; como achar a oportunidade no Nsight |
| NVIDIA, *Advanced API Performance: Async Compute and Overlap* | preencher os vãos de WFI com a fila assíncrona; o par certo de cargas [V] |
| NVIDIA, *Advanced API Performance: Async Copy* | o motor de cópia é independente: cópia na fila própria é paralelismo total [V] (base do S2) |
| NVIDIA, *Advanced API Performance: Synchronization* | várias filas de compute não se sobrepõem sem o agendamento por hardware (HAGS) [V] |
| NVIDIA, *Advanced API Performance: Descriptors* | bindless e tabelas grandes (base do C3) |
| M. Pettineo, *GPU Memory Pools in D3D12* | onde cada tipo de heap mora e quanto custa ler e escrever em cada um |

---

## 4. Material interno

| Fonte | Onde | Restrição |
|---|---|---|
| Ideia D (v2, v3) e Fase 0 | docs do Project: `claude/ideia-D-design.md`, `claude/ideia-D-fase0-resultados.md` | o R14 do v3 está errado (rótulo do contador) |
| Ideia E (DXIL original do contêiner) | `claude/ideia-E-dxil-original.md` | — |
| GDK e DLLs adquiridos pelo Matt | no PC dele | análise quando ele pedir; **publicar qualquer coisa derivada exige perguntar antes** |
| Logs de referência | foxycat: perf11 `foxhound-20261201-193438`, perf14 `-20261201-230344`, perf16 `-20261202-202744`; foxydillo: d1 run 2 (início 23:08Z) | ficam no PC; não vão para o repositório |
