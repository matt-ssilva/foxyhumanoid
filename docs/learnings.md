# foxyhumanoid — placar, descartes e lições (fase 3.4)

Ler **antes** de propor uma mudança: o que já foi tentado, com que número e por que ficou ou saiu.
Cada run do PC vira uma linha do placar (§1). Cada descarte vai para o §2 com o número que o decidiu.
Cada erro de processo ou surpresa vira uma lição no §3. Não apagar linhas: corrigir com uma nova.

Convenção: [V] medido ou lido no código; [I] inferência; [?] não sei.

---

## 1. Placar de builds

### 1.1 Mesma carga, régua do foxycat (bin de 65–75 mil chamadas de lista por frame, sem DLSS, `scripts/log-bins.py`)

Esta é a régua oficial para fps. "Envio" = ms de trabalho da thread de envio por frame; "Present" = ms que o
jogo espera no present por frame.

| Build | Data | O que muda | Frame | fps | µs/chamada | Envio | Present | Decisão |
|---|---|---|---|---|---|---|---|---|
| perf11 | 2026-12-01 | base fixa (`VICTORY_CARD_SPANS`, perfilador) | 104 ms | 9,6 | 7,03 | 72 | 26 | referência |
| perf14 | 2026-12-01 | `VICTORY_READY_VIEWS` (`readable` uma vez por época da lista) | **95 ms** | **10,5** | 6,21 | 68 | 16 | aceita (entrou na perf16) |
| perf16 + `SUBMIT_FRAMES=2` | 2026-12-02 | dois frames de envio em voo | 108 ms | 9,3 | 6,22 | 81–91 | 0 | `SUBMIT_FRAMES=2` descartado |
| h1, run 1 | 2026-12-03 | foxycat perf16 + foxydillo d1 (`CBV_PC=0`) | ~300 ms | ~3,3 | — | — | — | **inválida**: pipelines não compilados (lição 19); cena escura |
| **h1** | — | foxycat perf16 + foxydillo d1 (`CBV_PC=0`) | — | — | — | — | — | critério: sem travar e ≤ 95 ms (alvo ≤ 88 ms) |

Logs de referência no PC (pasta de logs do foxycat): perf11 = `foxhound-20261201-193438.log`,
perf14 = `-20261201-230344`, perf16 + `SUBMIT_FRAMES=2` = `-20261202-202744`.

Histórico mais antigo, outra carga (não comparar com a tabela): a perf2 (`VICTORY_PLACED_AHEAD`, fim da espera
pela placa) foi de 14,1 para 18,3 fps na cena em que foi medida, o maior ganho do foxycat.

### 1.2 Régua do foxydillo (janelas com ≥ 30 mil chamadas finas por frame, `scripts/log-perf.py`, com `VICTORY_MIRROR_STATS=1`)

Métricas por chamada e por grupo; comparáveis entre si, **não** com a tabela 1.1.

| Run | O que muda | Fina µs | Fresca µs/grupo | Tabelas µs/chamada | Envio prep/async ms | Placa ocupada | Present ms | Decisão |
|---|---|---|---|---|---|---|---|---|
| d0d (2 logs) | contadores por classe de entrada | 8,4 | 11,1–11,8 | 5,5–5,8 | 81–83 / 83–84 | 69–70% | 36–41 | referência (~125–129 ms/frame) |
| d1 `CBV=0` (run 1) | d1 compilada, desligada | ≈ d0d | 11,3 | — | — | 72% | — | interruptor neutro confirmado |
| **d1 `CBV=1` (run 2, 23:08Z)** | CBV de tabela fresca lido da cópia | **6,66** | **7,91** | **4,15** | **73 / 76** | 83% | 23 | aceita (~113 ms/frame, −12%), com bug visual |
| d1b + `PC=0` | exclusão de leituras não-CBV | 7,89 | 10,48 | 5,24 | 78 / 80 | 78% | 29 | descartada (regrediu) |
| d1p16 (60–100 s) | perf16 portada sobre a d1, `PC` ligado | 7,60 | 8,63 | 4,31 | 68,5 / 70,6 | 77% | — | travou aos 102 s |

### 1.2b Carga "parado" (2026-12-03, `scripts/bench.py`, bins de desenhos por frame)

A partir de 2026-12-03 a régua oficial é a carga "parado": `bench\parado.txt` aperta A na tela inicial e o
personagem fica parado no começo do jogo; `VICTORY_INPUT_PLAY_TAIL=2400` (~4 min de mundo); a run termina sozinha.
A vista oscila entre ~7 mil desenhos/frame ("baixa") e ~12-13 mil ("alta"); comparar bin a bin. Ruído entre runs
iguais: ~3% (R1→R2). Critério de aceite: ≥ max(5%, 2× ruído) ≈ 6% no fps da fase baixa, sem travar.
"Placa" = ms por frame que a placa trabalha pelos próprios carimbos (linha `spans`).

| Run | Build | O que muda | Baixa ms / fps | Alta ms / fps | Envio | Placa | Decisão |
|---|---|---|---|---|---|---|---|
| R1 | h1 | referência (d1 ligada, `CBV_PC=0`), sem perfil | 86,6 / 11,54 | 109,7 / 9,11 | 70 | — | referência |
| R2 | h2 | perfilador corrigido + perfil 120-180 s (comportamento = h1) | 84,3 / 11,87 | 107,7 / 9,29 | 67 | 74-76 | referência da h2; ruído ~3% |
| R3 | h2 | `VICTORY_UNNAMED_NULL=1` | ~570 / 1,75 | — | 518 | — | **descartada** (§2) |
| R4 | h2 | `VICTORY_ONE_CACHE=1` | — | — | — | — | GPU travou aos ~80 s (d1) |
| R5 | h2 | `VICTORY_MIRROR_CBV=0` (d1 desligada) | 86,0 / 11,62 | 108,4 / 9,22 | 74 | 57-65 | d1 ≈ neutra em fps sem DLSS |
| R6 | h2 | d1 desligada + `ONE_CACHE=1` | 84,1 / 11,89 | 113,3 / 8,83 | 75 | 61 | neutro: não aceito |
| R7 | h2 | **DLSS Performance** (d1 ligada) | **71,8 / 13,92** | 95,8 / 10,44 | 51 | 51-54 | **+2,05 fps**: teste humano (configuração, não código) |
| R8 | h2 | DLSS Performance + d1 desligada | 77,4 / 12,92 | 105,2 / 9,51 | 58 | 56-57 | pior que R7: com DLSS a d1 fica ligada |
| R9 | h3 | R7 + `VICTORY_APU_ASYNC=1` | 73,2 / 13,67 | 95,4 / 10,48 | 48 | 52-56 | neutro: áudio fora do caminho crítico (thread de áudio 79%→62%) |
| R10 | h3 | configuração da R7 (APU síncrono) | 72,9 / 13,72 | 97,2 / 10,29 | 51 | — | **confirma a R7** (1,5%) |
| R11 | h3 | DLSS Ultra Performance, d1 ligada | — | — | — | — | GPU travou aos ~150 s (d1) |
| R12 | h3 | DLSS Ultra Performance, d1 desligada | 73,3 / 13,64 | 100,5 / 9,95 | 54 | 48-50 | +0,7 fps sobre R8 com a cena a 33%: só se o Matt aceitar a imagem |
| R13 | h4 | DLSS Performance, d1 desligada (buffer de áudio por thread) | 77,3 / 12,93 | 106,1 / 9,42 | 53 | — | = R8: configuração estável; h4 neutra |
| R14 | h4 | R13 + `VICTORY_SUBMIT_FRAMES=2` | 73,8 / 13,54 | 100,2 / 9,99 | 54 | 58 | +4,7%: present 20→0 ms, placa 80→87%; repetir |
| R15 | h4 | repete R14 | 79,3 / 12,61 | — | 58 | — | não se confirma (média ~+1%): `SUBMIT_FRAMES=2` não aceito |
| R16 | h4 | DLSS **Balanced**, d1 desligada | 77,0 / 12,99 | 105,0 / 9,52 | 54 | 57-59 | = Performance: sem a d1 o limite é a CPU; Balanced dá imagem melhor de graça |
| R17 | h4d (diag) | DLSS Performance + d1 ligada + `VICTORY_D3D12_DRED=light`, 4800 frames | — | — | — | — | sem travar: o travamento da d1 segue sem nome (uma tentativa só) |

**Dia 2026-12-03 (h5/h6, depois da crítica do Matt: "só alterações baratas").** A partir daqui a comparação
principal é a linha `fit` do `bench.py`: uma reta de ms contra desenhos por janela, lida a 6 mil e a 12 mil
desenhos, porque a mistura das fases muda de run para run (lição 26). Ruído dela entre runs iguais: ~1–3%.

| Run | Build | O que muda | fit a 6k (ms / fps) | CPU do processo | Decisão |
|---|---|---|---|---|---|
| S1 | h5 | base (DLSS Performance, d1 desligada, perfil) | 79,4 / 12,60 | 8,9 de 12 | referência do dia (baixa 12,97 fps = R13) |
| S2 | h5 | `VICTORY_CVV=1`: tabelas por slot (strides, BVT) na VRAM pelo NVAPI | 84,4 / 11,85 (resíduo 9,8) | 8,8 | **descartada**: tradução 6,94 → 7,25 µs/chamada; escrita espalhada de 4 B em memória combinada pela PCIe |
| S3 | h5 | `VICTORY_CVV=2`: blocos de scratch na VRAM (só ~130 MB cabem sem ReBAR) | 80,0 / 12,50 | 8,9 | neutra (13.226 pedidos recusados por falta de espaço); reabrir só com o BAR inteiro |
| S4 | h5 | `VICTORY_SCRATCH_SPARE_MB=512` | 82,5 / 12,12 | 8,9 | neutra/pior: a criação de blocos não era o que travava |
| D1 | h5d (diag) | d1 ligada + DRED light + `VICTORY_SHADER_SAVE` | — | — | **travou aos ~90 s; DRED nomeou o comando** (§3, lição 33) |
| C1 | h6 | `VICTORY_VIEW_CENSUS=1` (contadores; mede, não compara fps) | 92,2 / 10,85 | 8,9 | números da proposta 3 (lição 34) |
| C2 | h6b | censo por tipo de registro | — | — | views de recurso ~2.100 distintas/minuto; CBV e placed churnam (proposta 3 §5) |
| V1 | h7 | `VICTORY_VIEW_CACHE=1` (F1a: views de textura guardadas entre gravações) | 87,8 / 11,39 | 8,8 | **não mede o que queria**: o cache acerta (~5.400 usos/frame, 0 velhas) mas as views feitas só caem de ~21,7 mil para ~20 mil por frame: o grosso são views de buffer em memória do jogo (placed), que não cabem em cache; e a run teve 15% das threads de tradução no kernel criando blocos de scratch (ruído do commit, lição 36). Fica desligado |
| B1 | h8c | base da noite (DLSS Performance, d1 desligada, perfil) | 83,1 / 12,04 | 8,8 | **onde o frame espera** (lição 39): placa ~86% ocupada (~88 ms de trabalho por frame a ~8–13 mil desenhos); thread de envio ~75 ms de preparo por frame + ~25 ms de devolução |
| B2 | h8c | DLSS desligado (escala do próprio jogo) | 88,4 / 11,31 | 9,0 | a placa trabalha 91,7 contra 88,8 ms: **a GPU não é limitada por pixel**; o custo dela é por desenho, geometria, compute ou passes nossos |
| C1 | h15 | base do A/B (mesmo binário, `VICTORY_TELL_EARLY` desligado) | 85,6 / 11,68 (a 12k: 8,49) | 8,9 | referência do A/B |
| C2 | h15 | `VICTORY_TELL_EARLY=1`: o jogo avisado antes da devolução do que os shaders escreveram | **78,8 / 12,70** (a 12k: 9,14) | 9,2 | **+8,7% / +7,7%**: o jogo esperava o nosso pouso; a placa parada "com o jogo sem submeter" caiu de ~9 para ~0,4 ms por frame, a espera do present de 22 para 11 ms. O spin do jogo quase não mudou (38% → 35%): ele espera outra coisa |
| C3 | h15b | `VICTORY_TELL_EARLY=2`: as leituras explícitas (queries, cópias de leitura) entram antes do aviso; só a devolução do que os shaders escreveram fica para depois | 79,1 / 12,64 (a 12k: 9,02) | 9,1 | mantém o ganho (+8,2% / +6,2%) com menos risco; 4 runs de estabilidade e o teste visual do Matt antes de virar padrão |
| C4 | h15b | igual à C3 | 84,8 / 11,80 (a 12k: 8,66) | 8,7 | **derruba o "+8%"**: mesma configuração, ~7% mais lenta que a C3; o tempo de tradução por chamada variou 7,05 → 8,44 µs (lição 41) |
| C5 | h15b | base (aviso antecipado desligado) | 83,0 / 12,05 | 8,9 | — |
| T1 | h15b | base | 86,3 / 11,59 | — | sem pressão de memória: as três bases sem pressão (C1, T1, SA1) deram 86,0–86,3 ms |
| SB1 | h16 | `VICTORY_TELL_EARLY=2 VICTORY_PRESSURE=1 VICTORY_READBACK_POOL=1` | 80,2 / 12,47 (a 12k: 116,1 ms) | — | kernel (`win32u`) nas threads de tradução 13,8% → 1,5%; buffers de leitura 20,8 reaproveitados contra 2,1 criados por frame |
| SA1 | h16 | base | 86,2 / 11,60 (a 12k: 121,7 ms) | — | — |
| SP1 | h16 | só `VICTORY_PRESSURE=1` | **80,4 / 12,44** (a 12k: **106,8 ms, 9,36 fps**) | — | **a pressão sozinha dá o ganho** (lição 42) |
| G1 | h14bd (diag) | `VICTORY_GPU_TIMING=1` + DRED light | — | — | não mede: o tempo por comando precisa das notas do DRED completo (`dred_on()` é falso com `light`) |
| G2 | h14bd (diag) | `VICTORY_GPU_TIMING=1 VICTORY_D3D12_DRED=1`: **mapa da GPU por comando** | — | — | comandos do jogo somam ~55 ms por frame (a ~5 mil desenhos): execuções indiretas 36 ms em ~4.800, dispatches 12,5 ms em ~1.150, malhas 2,9, desenhos 1,6, cópias de alias 1,5. Cauda longa (1.197 tipos). Os maiores: `CS_Gather_Classified` (776d835da5ffa646) 4,45 ms, `CS_ProjDecalReduceClassification_Scalarized` (1f1fbd86759b3da2) 4,13 ms, `PS_CompositeIndirectDrawBlend` (e732…/456f02b52910aabc) 2,2 ms, `CS_RayMiss` (06bb6e728c7c99bf) 1,35 ms. O resto do trabalho da placa (~25–30 ms) são passes nossos (~650 hashes e ~400 comparações por frame) e as filas |
| L1 | h16 | padrão novo + `VICTORY_LEAVE_OUT` com as duas classificações de decal (8,6 ms de GPU) | 79,7 / 12,55 (a 12k: 109,5 ms) | — | **sem ganho** contra a SP1 (80,4 / 106,8): cortar GPU não paga enquanto a CPU segura o frame (lição 43) |
| CC1 | h17ad (diag) | `VICTORY_CACHE2=1`: **censo do cache novo** (nível 1, só conta) | 84,5 / 11,84 (diag, com perfil) | 8,9 | por frame no mundo: a GPU pousa **8,6 MB** na memória do jogo, **6,6 MB (77%) em blocos que o jogo nunca tocou**; o jogo escreve 76 MB (37,7 em blocos escritos na maioria dos frames, 34,5 nos de vez em quando); refreshes leem 42 MB; stream 4,8 MB. 422 alocações com o ponto do exe. Confere com a linha `landed per frame` (8,0 MB) |
| CC2 | h17ad | CC1 + `VICTORY_CACHE2_READS=16` (amostragem de leitura) | — | — | 469 leituras do jogo em 2.352 blocos amostrados, mas 1.748 tocados antes por nós: a medida ficava censurada (corrigido na h17bd) |
| CC3 | h17bd | CC2, blocos tocados por nós ficam sem acesso de novo | — | — | só uma alocação amostrável (privada, não write-combined, title+0x1e1d186): o jogo leu 69 de 841 |
| CC4 | h17cd | `VICTORY_CACHE2_READS=8 VICTORY_CACHE2_READS_WC=1` | — | — | **caiu** (0xC0000005 aos 2:55): leitura do jogo num bloco que outra thread acabara de devolver; o tratador deixou passar (corrigido na h17ed, lição 44) |
| CC5 | h17ed | igual à CC4 | 102 / 9,8 (diag; a amostragem custa) | — | sem queda, 13 acessos refeitos. **Na alocação write-combined de 1.339 MB (title+0x1e1d4db) o jogo leu 0 de 13.321 amostras**; na privada de 1.218 MB (title+0x1e1d186), 107 de 776 |
| L3A1–3 | h17f (release) | `VICTORY_CACHE2=3` (nível 3, primeira forma) | 78,9 / 75,8 / 75,4 → **76,7 / 13,0** (a 12k: 103,0) | 9,1–9,6 | **não passou** (critério ≥ +5%): o vigia pegou o jogo lendo **0x989a5f190**, na alocação write-combined de 1.339 MB (title+0x1e1d4db), nas três runs, logo no começo; a alocação voltou a ter devolução e o nível 3 ficou quase desligado |
| L3B1–3 | h17f (release) | base, intercalada com as A | 74,8 / 74,8 / 74,2 → **74,6 / 13,4** (a 12k: 103,3) | 9,6–9,8 | a régua da tarde (pode diferir da SP1 da noite por estado do PC) |
| L2A/L2B | h16 (release) + h16d | "nível 2, primeira forma": `VICTORY_STORE_BESIDE=1 VICTORY_GUARD_HOT=50` | A 74,0 / 75,6 / 74,8 → 74,8; "B" 75,4 / 76,1 / 76,3 → 75,9 (a 12k: 102,8 contra 105,6) | — | **inválido**: os dois interruptores já estão na lista padrão do launcher desde 28/11 (upstream, sessão opt1); as oito runs tiveram a mesma configuração. Serve de medida de ruído: configurações iguais, 1,5% de diferença nas médias de 3 (lição 45) |
| G2A1–3 | h17g (release) | `VICTORY_GUARD_FRAMES=32` (nível 2 de verdade: guardas descansando por frames) | 239,2 / 235,6 / 241,9 → **238,9 / 4,19** (a 12k: 324 / 321 / 330 ms) | 9,5–9,6 | **reprovado, −68%**: refreshes da thread de envio 104–111 ms por frame contra 13,4–13,6 (médias por run na fase de mundo); 36–39 mil proteções poupadas por frame, cada uma uma cópia; só ~13 dos 80–93 blocos abertos por frame eram reaberturas logo após a guarda (lição 46). As três terminaram pela reprodução, sem queda |
| G2B1–3 | h17g (release) | base, intercalada | 75,4 / 76,2 / 73,9 → **75,2 / 13,30** (a 12k: 104 / 105 / 101 ms) | 9,6 | régua |
| G2DA/G2DB | h17gd (diag) | o par em diagnóstico: `VICTORY_GUARD_FRAMES=32` contra sem ele, fase de mundo | DA 248,2 / 4,03; DB 75,5 / 13,25 | 9,5–9,7 | a troca de proteções caiu como previsto: blocos protegidos de novo por frame **185 contra 407 (−55%)**, ms trocando proteções (todas as threads) **6,6 contra 37,6 (−82%)**. Mas o refresh da thread de envio subiu de **14,8 para 112,8 ms** (65 flushes por frame, 514 blocos descansando, copiados a cada um). Poupou ~31 ms espalhados pelas threads e pôs ~98 ms no caminho da thread de envio. Na base, cada proteção custa ~92 µs (37,6 ms / 407): é o preço a atacar |
| LZA1–3 | h17h (release) | `VICTORY_LAZY_BACK=1` (nível 3 de verdade: devolução sob demanda por cópia) | 129,8 / 118,0 / 125,8 → **124,5 / 8,0** (a 12k: 167 / 159 / 160 ms) | — | **reprovado, −40%**. As três terminaram pela reprodução, sem queda. Ver o par em diagnóstico |
| LZB1–3 | h17h (release) | base, intercalada | 74,1 / 72,8 / 75,7 → **74,2 / 13,5** (a 12k: 103 / 106 / 104 ms) | — | régua |
| LZDA/LZDB | h17hd (diag) | o par em diagnóstico, fase de mundo | DA 107,8 / 9,3; DB 75,8 / 13,2 | DA 7,3, DB 9,6 | as cópias que mais buscam (0x171ba90000 e 0x171b910000+0xff000, 1,03 MB cada) **não entraram**: continuaram buscadas, e os MB buscados caíram só 7% (13,97 contra 15,04), o pouso nada (28,1 contra 28,1 ms). Entraram ~27 cópias (5 MB declarados por frame) que quase não eram buscadas. O custo ficou: o trecho "cópias na memória da placa" da thread de envio subiu de 6,3 para 22,1 ms (~30 retratos por frame, cada um uma lista e uma cerca) e uma volta por frame de caminho nosso (cópia segura em 0x992adc000) prende a próxima submissão até a placa rodar a última escrita. A thread de envio foi de 63 para 128 ms por frame, e a placa ficou ociosa 56 contra 18 ms. Nenhuma volta pelo jogo (lição 47) |

**Bisseção do travamento da d1 (2026-12-03, tarde; builds de diagnóstico com DRED light, carga "parado",
`VICTORY_INPUT_PLAY_TAIL=900–1500`).** Todo travamento foi `0x887A0006` sem falha de página, numa execução
indireta de malha (`kind 10`) que lê CBVs de duas tabelas frescas além do vão (user data 9 e 10), 34–54 s
depois de o mundo começar.

| Run | Build | d1 ligada + | Travou? | Onde | Leitura |
|---|---|---|---|---|---|
| D1 | h5d | — | sim | `[mesh b7a81f5b96f4ca93, pixel 43e24028d4a1faef]`, execução indireta 75 | — |
| D2 | h8d | `VICTORY_MIRROR_YOUNG=4` (não serve cópia com menos de 4 frames) | sim | a mesma | nenhuma cópia jovem foi pulada: hipótese das cópias novas **falsa** |
| D3 | h8bd | `VICTORY_MIRROR_SKIP=b7a81f5b96f4ca93,43e24028d4a1faef` | não | — | inconclusivo (uma run) |
| D4 | h8bd | — (controle) | sim | `[mesh 94172d16747ed84e, pixel 6227ed697ccd4b95]`, execução 68 | é uma família de desenhos, não um só |
| D5 | h8cd | `VICTORY_MIRROR_EXACT=1` (só os bytes do CBV, não blocos de 64 KiB) | não | — | — |
| D6 | h8cd | `VICTORY_MIRROR_EXACT=1` | sim | execução 75 | EXACT **não resolve** |
| D7 | h8cd | `VICTORY_RELAY_COPY=0` | sim | `[mesh 9bfc2a16c35cb95b, …]`, execução 76 | a fila de cópia do relay não é |
| D8 | h8cd | `VICTORY_MIRROR_CBV_EXCLUDE=1` (d1b) | sim | `[mesh ea2eadde55090b27, …]`, execução 109 | a exclusão da d1b não resolve |
| D9 | h8cd | `VICTORY_RELAY=0` | **não** (4 min de mundo) | — | **primeira pista forte: d1 × relay** |
| P1 | h8c (release) | `VICTORY_RELAY=0` | **sim**, ~4,5 min depois de o mundo começar (sem breadcrumbs na release) | — | a D9 passou por sorte: o relay **não** é o gatilho; e sem ele o fps cai para ~6 |
| MA1 | h8cd | `VICTORY_CARD_STEPS=0` | **sim**, mundo+65 s, mas **outro defeito**: falha de página em scratch de lista já liberado, depois de 1,15 s preparando uma submissão | — | sem os passos na placa os refreshes passam de 20 GB/s checados; caminho fora de uso, não informa sobre a d1 |
| MC1 | h9d | `VICTORY_MIRROR_COPIED=0` (350 constant buffers por frame no caminho antigo, de ~134 mil) | não, mas só ~2 min de mundo (primeira run do build: o cache de pipelines recompila) | — | não conta |
| MC2 | h9d | idem, com mais tempo de mundo | **sim**, mundo+50 s | malha 9bfc2a16c35cb95b, execução 76 (a mesma de antes) | as cópias do título **não** são a causa |
| MD1 | h10d | `VICTORY_MIRROR_CBV_FOR=draws` (d1 só nos estágios gráficos) | não (~6 min de mundo) | — | — |
| MD2 | h10d | `VICTORY_MIRROR_CBV_FOR=dispatches` | não (~6 min) | — | — |
| MD3 | h10d | `draws` de novo | não (~6 min) | — | — |
| MD4 | h10d | `draws` de novo | **sim**, mundo+29 s | malha 9bfc2a16c35cb95b, execução 73 | MD1/MD3 passaram por sorte: o defeito está nas constantes do próprio draw de malha |
| MV1 | h11d | `VICTORY_MIRROR_CBV_VIEW=1` (bytes da d1 por uma view comum da cópia) | não | — | não decide: só ~900 de ~15 mil constant buffers por frame começam em 256 bytes da cópia |
| MW1 | h12d | `VICTORY_MIRROR_WRITTEN=0` | não | — | não decide: 14,4 mil de 14,4 mil candidatos moram em cópias que shaders escrevem (sobram 18 por frame) |
| MS1 | h13d | `VICTORY_MIRROR_CBV=0 VICTORY_MIRROR_SNAP=1` (d1 desligada; os bytes do caminho antigo lidos pelo caminho da BVT) | não | — | não decide: a corrida de views segurava cada bloco de scratch (2.048 de 4 MiB antes do mundo) e encheu |
| MS2 | h14d | idem, só os buffers entre passos da placa | não | — | não decide: com o envio fora da linha os slots passam por `constant_at`, e nenhuma entrada foi escrita |
| MS3 | h14bd | idem, também no envio | não (~6 min) | — | ~5 mil constant buffers por frame pela BVT com bytes de snapshot: 1 de 4 |
| MS4 | h14bd | idem | não (~6 min) | — | 2 de 4 |
| MS5 | h14bd | idem | não (~6 min) | — | 3 de 4 |
| MS6 | h14bd | idem | não (~6 min) | — | **4 de 4: o caminho pela BVT lê certo quando os bytes são um snapshot** |

### 1.3 Modelo de linha nova

```
| <build> | <data> | <uma mudança, nome do interruptor> | <ms> | <fps> | <µs/chamada> | <envio> | <present> | <aceita|descartada|pendente> (critério: ...) |
```
Junto da linha: SHA-256 da camada (do cabeçalho do log), nome do log, duração de cena, se travou, o que o
Matt viu, e o perfil (`logs/profile-<build>.txt`).

---

## 2. Descartes (com o número que decidiu)

| O quê | Número | Por quê não |
|---|---|---|
| Root CBVs no lugar de tabelas (perf12–perf15) | sem ganho na mesma carga | ficam em `perf/perf10` no foxycat |
| Juntar execuções indiretas (Ideia B) | custo fixo de ~0,1 µs por execução | não há o que ganhar |
| Pular barreiras repetidas | −3% de GPU | abaixo do critério de 5% |
| `VICTORY_SUBMIT_FRAMES=2` | 108 contra 95 ms; envio +12 ms por frame | a thread de envio vira o gargalo (mais bytes sob escritas em voo, refreshes um a um) |
| `VICTORY_PORT_CONSTANTS=1` / `VICTORY_INPLACE` (a GPU lê a memória do jogo pelo PCIe) | placa a 97–98%, ~10 fps | ler a RAM do PC pela GPU custa mais que copiar |
| Mais ou menos threads de tradução | sem ganho | disputa de CPU num 6C/12T |
| d1b (`VICTORY_MIRROR_CBV_EXCLUDE=1`) | tabelas relidas 9.600 → 5.100 por frame; fresca +30% | chave de cache mais específica mata o reaproveitamento; nem corrigiu o bug visual |
| Cache de amostradores (R14 da Fase 0) | o contador "62.500 `CreateSampler`/frame" era rótulo errado | não existem amostradores ali; a classe "outros" é cópia do cache de views da lista |
| d1 servindo CBV também de cópias na RAM do PC (`CBV_PC=1`) | GPU travada (`0x887A0006`) aos ~100 s, 2 de 2 runs | padrão virou `CBV_PC=0`; causa não achada |

---

| `VICTORY_UNNAMED_NULL=1` (entradas sem nome de tabelas frescas como nulo, C1) | R3: 1,75 fps; thread de envio 518 ms/frame | as entradas puladas também marcavam o slot do título como "de tabela"; sem a marca, as texturas escolhidas por índice passaram a ser refeitas em massa. Se voltar, manter a marca |
| `VICTORY_ONE_CACHE=1` no 3600X | R6: baixa +2%, alta −4% | dentro do ruído |
| `VICTORY_SUBMIT_FRAMES=2` com DLSS (h4) | R14 +4,7%, R15 −2,5% contra R13 | não se confirma; o present cai a 0 ms, mas a carga varia demais entre runs |
| `VICTORY_APU_ASYNC=1` (E2) | R9 = R7/R10 | funcionou (thread de áudio 79%→62%), mas o áudio não está no caminho crítico; fica desligado |
| Ideia E (usar o DXIL original do contêiner) | 2.314 de 2.314 shaders salvos na run D1 têm o bitcode trocado por 4 bytes `NOBC`; nenhum tem RTS0 | o compilador do console removeu o bitcode (`__XBOX_FULL_PRECOMPILE_PROMISE`): não há original para usar nesta build do jogo |
| `VICTORY_CVV=1` (tabelas por slot na VRAM) | S2: fit 11,85 contra 12,60 | escrever 4 B espalhados em memória combinada do outro lado da PCIe custa mais do que a GPU ganha lendo da VRAM |

## 3. Lições

1. **Mesma carga ou nada.** Comparar bins de chamadas por frame ou a mesma fase da run; µs por chamada e por
   grupo, não ms por frame de runs inteiras.
2. **Chave de cache mais específica custa reaproveitamento** (d1b). Medir `reusados`/`novos` antes de aceitar.
3. **Contador pode mentir pelo rótulo** (R14). Antes de basear uma frente num contador, conferir no código o
   que ele de fato conta.
4. **Mais trabalho em voo não é de graça** (`SUBMIT_FRAMES=2`): a thread de envio é um gargalo e paga por
   cada byte escrito enquanto há envios em voo.
5. **A GPU lendo a RAM do PC pelo PCIe é pior do que copiar** (`PORT_CONSTANTS`).
6. **A GPU não está limitada por pixel**: sem DLSS ~54 ms, com DLSS Performance 48–50 ms. Ela está parada
   esperando esvaziar (WFI em 47% do frame, SMs a 16%, ~670 trocas de subcanal). Atacar serialização, não
   resolução.
7. **CPU só vira fps até onde a GPU deixa.** Com a d1 a placa ficou ~83–86% ocupada; dali em diante, cada ms
   de CPU rende menos.
8. **50 s de cena não separam ganhos de ~7%.** Precisa de ≥ 3 min de cena (a cena 3D começa 50–85 s depois
   de abrir e os primeiros minutos fazem streaming de texturas).
9. **O launcher regrava o `launcher.ini`** ao clicar Play e ao fechar: editar só com ele fechado e conferir a
   linha `switches:` no cabeçalho do log.
10. **A cópia para o PC já entregou versão antiga em cache**: conferir o SHA-256 no PC depois de copiar (o
    launcher 0.9 mostra o hash e o grava no log).
11. **Mudar o tradutor muda a chave do cache mesmo com os interruptores desligados**: uma preparação de ~1 h.
    Builds só de host passam direto.
12. **Copiar milhares de arquivos pelo vínculo com o PC é lento** (~1 MB/s): não copiar o cache de shaders
    (51 mil arquivos); deixar o layer traduzir de novo (~154 s).
13. **Configuração de build rende sem mudar código**: LTO "fat" + `codegen-units=1` deu 22,65 → 23,70 fps
    (+4,6%) em outro fork. A `dist` já usa isso.
14. **Runs com e sem `VICTORY_MIRROR_STATS=1` não comparam exato** [I]: os contadores custam CPU. Registrar
    sempre se estavam ligados.
15. **Amostra de 2 não prova causa** (as quedas da d1): tratar como risco e proteger o padrão, sem concluir.
16. **Conferir o requisito de plataforma antes de planejar uma frente — e conferir de novo antes de descartar.**
    Os caminhos de escrita direta na memória da placa (`VICTORY_WINDOWS_BAR_MB`, `VICTORY_WC_BAR`,
    `VICTORY_SEND_BAR`) usam GPU upload heaps, que pedem Windows 11 build 26080. **Corrigido no mesmo dia:** na
    NVIDIA o NVAPI dá a mesma memória no Windows 10 (`NvAPI_D3D12_CreateCommittedResource` com
    `NV_D3D12_RESOURCE_FLAG_CPUVISIBLE_VIDMEM`, R465+, só para buffers de upload; `crate::nvapi`, `VICTORY_CVV`).
    O documento da NVIDIA que ensina isso estava listado em `references.md` e não tinha sido lido.
17. **Procurar no código antes de propor.** São 499 interruptores `VICTORY_*`; a rota gravada e reproduzida
    (`VICTORY_INPUT_RECORD/PLAY`) e o agrupamento por L3 (`VICTORY_ONE_CACHE`) já existiam quando a automação
    e a afinidade de threads foram pensadas do zero (2026-12-03).
18. **O que está instalado tem de dizer o que é.** Até 2026-12-03 a instalação do foxyhumanoid tinha o
    `README.txt` do Foxhound e nenhuma descrição da build; agora o launcher lê `foxyhumanoid-layer.txt`.
19. **Nunca copiar `cache\pipelines\warm-done.txt` de outra instalação.** A preparação marca ali o que já
    compilou, com uma impressão que não inclui o exe; o cache do driver da NVIDIA é por exe. Copiado do
    foxydillo, ele fez a primeira run da h1 pular os 83.584 pipelines ("83584 made before, 0 to make"): o
    jogo compilou tudo na hora, a ~3,3 fps, com a cena escura (2026-12-03, log `foxyhumanoid-20261203-023153`).
    O arquivo foi renomeado para `warm-done-foxydillo.txt`, e a próxima preparação compila tudo.
20. **A d1 troca CPU por GPU.** Sem DLSS, desligá-la tira ~10 ms de GPU por frame (constantes lidas por
    `rawBufferLoad` em vez do caminho de CBV) e põe ~7 ms na thread de envio: fps iguais (R2 × R5). Com DLSS, a
    GPU sobra e a d1 vale ~1 fps (R7 × R8). Medir as duas faixas antes de julgar uma mudança.
21. **~~Nenhum estágio está saturado~~ — errado: a CPU está saturada no total.** Cada thread isolada fica
    abaixo de 100% (tradução 61%, envio 49%), mas a soma de CPU de todas as runs com perfil ficou presa em
    548–570 s por minuto (~9,3 dos 12 processadores lógicos), fosse o fps 11,9 ou 13,9; as threads de tradução
    ficam prontas 70% do tempo e rodam 56%. Num Zen 2 com SMT isso é a máquina cheia. Por isso os interruptores
    davam ruído: o que um economizava, outra thread consumia. Somar a CPU do processo antes de dizer "cadeia de
    esperas" (linha `process:` desde a h5).
22. **A thread de áudio do jogo é a mais ocupada (79%)**, e um terço disso é o nosso Opus síncrono
    (`XApuEnqueueCommand`) mais o reverb. Daí a h3 (`VICTORY_APU_ASYNC`).
23. **O launcher fica escondido depois que o jogo termina** e volta pela barra de tarefas; fechar pelo botão Close
    regrava o `launcher.ini` com o texto da caixa. Sequência segura na automação: trazer, Close, editar o ini, abrir,
    Play. Na caixa de texto, Enter é o Play (nova linha = Ctrl+Enter).
24. **O CI tem testes instáveis em `watch.rs`** (`a_write_opens_the_view_it_goes_through`, depois
    `faults_that_take_no_lock_tell_the_same`): falharam em commits que não tocam no `watch` (2026-12-03). Eles mexem em
    proteção de memória e no tratador de exceções do processo inteiro e se atrapalham em paralelo. Não bloquear por eles;
    rodá-los em série é a correção provável.
25. **O travamento da d1 não depende das cópias do PC**: com `CBV_PC=0`, a GPU parou 2 vezes em 6 runs com a d1
    ligada (aos ~76-80 s); nenhuma das 3 runs com a d1 desligada travou.
26. **A carga "parado" depende do fps:** a câmera ociosa do jogo parece disparar por tempo real, então a mistura das
    fases baixa/alta muda de run para run (a R15 nem teve fase alta). Comparar só bin a bin; com diferenças < 5%,
    repetir antes de concluir.
27. **A chave de pipelines (`warm-done.txt`) não muda entre release e diagnóstico**, mas o cache do driver é por exe:
    a primeira run de um exe novo (como `foxyhumanoid-layer-diag.exe`) precisa renomear o `warm-done.txt` para a
    preparação compilar de novo (como na lição 19).
28. **Rodadas agendadas podem chegar horas atrasadas** (as das 05:45 e 06:47 chegaram às 09:01): o laço automático
    não pode depender só delas. Manter a sessão trabalhando enquanto houver run em andamento, ou agendar com folga.
29. **O acesso de uso do computador expira após 2 horas sem uso**: um laço que para por mais tempo precisa da
    aprovação do Matt de novo. Planejar as runs longas (preparação de ~1 h) sem pausas maiores que isso.
30. **Estudar a referência antes de girar interruptores.** A madrugada de 2026-12-03 rodou 17 runs de
    interruptores que já existiam; o único ganho foi o DLSS (configuração). O Matt cobrou estudo. Regra: cada
    frente abre com um doc curto (referência lida, números, critério) antes de código ou run.
31. **O ReBAR não vale para o layer** (sonda do NVAPI na h5): só 224 MB de VRAM visível pela CPU, 186 MB
    livres. Com o BAR inteiro seriam ~8 GB. Ou está desligado no BIOS, ou o driver da NVIDIA só o libera para
    jogos da lista dele (perfil por exe). As frentes de VRAM mapeada ficam limitadas a isso até resolver.
32. **Memória combinada do outro lado da PCIe é boa para escrita em sequência, ruim para escrita espalhada**
    (S2): as tabelas por slot recebem gravações de 4 B por todo lado; na VRAM elas pioraram a tradução.
33. **O travamento da d1 tem nome parcial** (D1, DRED): `victory host list 89`, comando 126 de 321, execução
    indireta de malha, pipeline `[mesh b7a81f5b96f4ca93, pixel 43e24028d4a1faef]`, ~90 s depois de abrir (início
    da cena, como todas as outras). O shader de malha não tem laço (todos os desvios vão para a frente): não é laço
    sem fim. Ele lê CBVs de tabelas além do vão (slots ~773 mil e ~1,5 milhão, servidos pela BVT) e um SRV raiz,
    que não tem verificação de limite. [I] Um CBV servido com valor errado no início da cena faz o shader ler o SRV
    raiz fora do buffer: falha de página, que a NVIDIA reporta como `0x887A0006`. Desenho da correção na
    proposta 3 (`docs/proposta-3-indirecao.md` §7).
34. **Censo das tabelas frescas** (C1, h6): ~85 mil tabelas frescas por frame contra ~38 mil diretas; as
    frescas começam espalhadas de 320 mil a 1,15 milhão no heap do jogo (o anel do jogo cobre esse trecho
    inteiro), as diretas quase todas abaixo de 384 mil. ~1,9 milhão de slots de tabelas frescas lidos por frame
    só para a chave do cache de tabelas. Descritores distintos: ~450 mil por janela de 12 frames e 1,6–3,7
    milhões por minuto, quase todos constantes por desenho (detalhe por tipo na C2).
35. **O travamento da d1 continua sem causa** (D1–D9, P1). Com a d1 ligada travou em 7 de 10 runs (inclusive com
    `VICTORY_RELAY=0` na P1, ~4,5 min de mundo); toda variante testada passou no máximo uma vez, então nenhuma
    resolve: cópias jovens, refresh exato, fila de cópia do relay, exclusão d1b, relay desligado. Sem a d1: 0
    travamentos em ~14 runs. O padrão é sempre o mesmo: execução indireta de malha que lê constantes de tabelas
    frescas, sem laço no shader e sem falha de página (dado errado fazendo a GPU trabalhar por segundos). Com uma
    taxa de ~70% por run, uma variante só "passa" com 4 runs seguidas sem travar (chance de sorte ~1%); uma run
    limpa não prova nada (lição aprendida duas vezes hoje: D5 e D9). Diferença que resta explicar: sem a d1 as
    constantes vão para o scratch da própria lista (cópia privada, `Step::Fill`); com a d1 elas são lidas da cópia
    do host, **compartilhada** entre listas e submissões e atualizada por cópias na fila da GPU. Uma corrida de
    escrita depois de leitura nessa cópia compartilhada é a suspeita principal.
    **Achado de leitura do código (depois da MA1):** os passos de uma submissão rodam na CPU, na ordem gravada,
    antes de a placa executar qualquer parte dela. Um `Fill` (caminho antigo) captura os bytes de um constant
    buffer como estão **no ponto do seu draw**; a cópia do host que a d1 lê guarda os bytes como estão **depois
    do último passo**. Um draw gravado antes de uma cópia do título (`Step::Copy`, ~900 por frame, ~450 bytes
    cada, cara de constantes por DMA) que escreve as suas constantes lê o que a cópia pôs lá. É uma diferença de
    semântica real, não hipótese; falta provar que é ela que trava. Teste: `VICTORY_MIRROR_COPIED=0` (h9) deixa no
    caminho antigo todo constant buffer em memória que alguma cópia do título já escreveu (aprendido em pedaços
    de 256 bytes). Os buffers "placed" (views sobre a cópia do host) já são lidos ao vivo hoje e não travam, então
    a F1c não depende disto: só os constant buffers precisam de snapshot.
36. **O custo de criar blocos de scratch varia de run para run** (win32u 4,6% na S4, 6,2% na S1, 15,1% na V1,
    12,6% na R16 das threads de tradução): depende de quanto commit sobra no PC naquela hora. É ruído de ±5% que
    esconde efeitos pequenos; comparar só com várias runs ou tirar o ruído antes (pool que não encolhe).
37. **Desligar o relay derruba o fps para ~6** (P1): ele é o que tira as buscas de volta do caminho crítico.
38. **O travamento da d1 vem dos bytes, não do caminho** (MS3–MS6, 2026-12-03). Com a d1 desligada e os
    constant buffers que os passos na placa trazem (~5 mil por frame, um snapshot no buffer entre passos)
    lidos pelos programas pela `SLOT_BVT`, como a d1 lê, foram 4 runs seguidas de ~6 min sem travar; com a d1
    (os mesmos programas, a cópia do host lida ao vivo) travou em 10 de 15. Ressalva: só ~1/3 dos constant
    buffers passa pelos passos na placa (o resto é preenchido na CPU e fica view). O que muda a cópia na placa
    entre o começo da submissão e o draw é o que falta achar; quase todo constant buffer da d1 mora numa cópia
    que shaders escrevem. Para a F1c isto libera o caminho: as views "placed" já leem a cópia ao vivo hoje.
    E o launcher passa a vir com a d1 desligada (ela ainda liga por "Further switches").
39. **Duas paredes da mesma altura** (B1, B2, 2026-12-03 à noite). A ~8 mil desenhos (95 ms por frame) a placa
    trabalha ~82–88 ms (86% ocupada) e a thread de envio prepara ~75 ms por frame (write watch 16,8; refreshes
    18,5, dos quais 7.837 de 8.898 já se sabe que não copiam nada; passos na placa 10–15; cópias na placa
    6–8; voos 7) e ainda gasta ~25 ms por frame devolvendo à memória do jogo o que os shaders escreveram. A
    tradução gasta ~470 ms de CPU por frame. Nenhuma mudança que mexa numa parede só pode dar muito fps: a
    outra segura. É por isso que os ganhos do dia foram nulos ou pequenos. A GPU não é limitada por pixel
    (B2). A placa fica parada ~15 ms por frame com o jogo sem submeter, o jogo gasta ~1 núcleo num laço de
    duas instruções, e o pouso só avisa o jogo depois da devolução (`relay_land`): a hipótese é que o jogo
    espera o nosso pouso. Teste: `VICTORY_TELL_EARLY=1` (h15).
40. **Conferir os descartes antes de recomendar** (2026-12-03 à noite). Recomendei "a GPU ler a memória do
    jogo no lugar" como a melhor proposta; ela estava na tabela de descartes (`VICTORY_INPLACE` /
    `VICTORY_PORT_CONSTANTS`: placa a 97–98%, ~10 fps). A regra 6 do roteiro existe para isso: ler §2 antes
    de qualquer proposta, não depois.
41. **Uma run não decide nada abaixo de ~10%** (C1–C5, 2026-12-03 à noite). Com o mesmo binário e a mesma
    configuração, duas runs deram 79,1 e 84,8 ms a 6 mil desenhos (C3, C4): o tempo de tradução por chamada
    varia ±10% entre runs (6,8–8,4 µs), e nas threads de tradução das runs lentas ~15% do tempo rodando está
    no kernel (`win32u`), 77% disso criando blocos de scratch (`CreateCommittedResource` + `MakeResident` em
    `take_chunk`) e 19% criando buffers de leitura de textura no fechamento de cada lista. As runs com "pressão
    de memória" (commit livre ~4 GB com o processo em ~19,7 GB) saíram mais rápidas em 3 de 3. Consequência: o
    "+8%" da C2 não estava provado, e os descartes de hoje baseados numa run só (S3, S4, V1) também não estão.
    Daqui em diante: A/B intercalado com pelo menos 3 runs de cada lado, o tempo de tradução por chamada e a
    pressão de memória anotados em cada run (`scripts/series.py` no PC).
42. **O modo "pressão de memória" deixa o jogo ~7% mais rápido** (2026-12-03, noite). Runs com pressão (natural:
    C2, C3, C5; forçada por `VICTORY_PRESSURE=1`: SB1, SP1): 78,9–83,0 ms a 6 mil desenhos, média 80,3. Sem
    pressão (C1, C4, T1, SA1): 84,8–86,3, média 85,8. A 12 mil desenhos, 106,8 contra 121,7 ms (SP1 × SA1). O
    mecanismo visível: o tempo no kernel das threads de tradução cai de ~14% para ~1,5%. O que a pressão faz:
    pré-carga de texturas a no máximo 64 MB por frame, blocos de scratch sobrando devolvidos a cada segundo,
    pools ociosos menores, a biblioteca de pipelines salva menos vezes; qual dessas partes rende ainda não
    foi separado. Vira padrão no launcher com `VICTORY_READBACK_POOL=1`; falta o teste visual do Matt (a
    pré-carga de texturas limitada pode deixar textura chegar mais tarde).
43. **Depois da pressão, quem segura o frame é a CPU** (L1, 2026-12-04 madrugada). Tirar ~8,6 ms de GPU por
    frame (as duas classificações de decal, pelo `VICTORY_LEAVE_OUT`) não mudou o fps (79,7 contra 80,4 ms a 6
    mil desenhos). A placa segue ~88% ocupada porque espera a thread de envio entre submissões, não porque o
    trabalho dela seja o caminho crítico. Próximo alvo: a thread de envio (~60–75 ms por frame de preparo) e a
    tradução; cortes de GPU só depois. Ressalva: não confirmei no log que os dois pipelines saíram de fato.

44. **O censo do cache novo (CC1–CC5, 2026-12-04) mede o que os níveis 2 e 3 vão mudar.** Da devolução
    (8,6 MB por frame) 77% cai em blocos que o jogo nunca tocou, e boa parte disso em memória
    write-combined, onde o jogo leu 0 de 13.321 amostras; numa alocação comum ele lê 14% do que a GPU
    escreve. O trabalho do mensageiro é dominado pelo lado do jogo: 67–84 MB escritos por frame achados pelo
    write watch, metade em blocos escritos só de vez em quando (o alvo do nível 2). Duas lições de método:
    (1) amostrar leituras deixando páginas sem acesso exige que **toda** falha num bloco já amostrado e
    acessível de novo seja refeita, porque outra thread pode ter devolvido o bloco entre a falha e o
    tratador (CC4 caiu assim); (2) nossos próprios acessos censuram a medida se devolvem o bloco de vez. **Correção (L3, mesma tarde):** "na write-combined de 1.339 MB o jogo leu 0 de 13.321" valia
    para os blocos onde algo foi devolvido; o vigia do nível 3, que amostra os intervalos deixados na placa,
    viu o jogo ler 0x989a5f190 ali nas três runs. Um buffer pequeno lido de volta, como a exposição das
    cutscenes escuras do upstream. Amostra sem leitura não prova que não há leitura.
45. **Ler a lista padrão do launcher antes de tratar um interruptor como novo** (2026-12-04). O "nível 2,
    primeira forma" (`VICTORY_STORE_BESIDE=1 VICTORY_GUARD_HOT=50`) e o caminho base do "nível 3"
    (`VICTORY_WC_NO_BACK=1`, `MIN_KB=1024`) já estavam ligados por padrão (`launcher/Launcher.cs`, a lista
    de interruptores): o A/B do nível 2 comparou a mesma configuração dos dois lados, e o nível 3 só
    acrescentou as cópias write-combined de menos de 1 MB, justamente as que o jogo lê (o vigia pegou
    0x989a5f190). Antes de propor ou medir um interruptor: `grep` dele no `Launcher.cs` e no cabeçalho
    `switches:` do último log. Como a lição 40, mas para o que já está ligado.
46. **Um bloco de view aberto custa uma cópia por pergunta, não por frame** (G2, 2026-12-04). Deixar
    abertos por frames os blocos que o jogo reescreve (`VICTORY_GUARD_FRAMES=32`) derrubou o jogo de 13,2
    para 4,2 fps: a view não tem write watch, então o bloco que descansa conta como escrito a cada
    pergunta, e um frame faz dezenas de submissões que perguntam pelo mesmo bloco (36–39 mil proteções
    poupadas por frame, refreshes de ~13,5 para 104–111 ms). A guarda que volta a cada frame é o preço de
    saber, entre duas submissões, se o jogo escreveu. O que se pode cortar é o custo de cada proteção,
    não a proteção.
47. **Conferir que o alvo entra antes de medir o ganho** (LZ, 2026-12-04). O nível 3 foi desenhado para as
    cópias write-combined que mais buscam (11,2 MB por frame), e elas não entraram: a regra de entrada
    (`alone`, `lazy_fit`) deixou de fora justamente essas, e o lote mediu o custo da máquina sobre cópias
    que quase não buscavam (−40% de fps, −7% de MB buscados). Antes do A/B, uma run curta em diagnóstico
    com a linha da peça listando **quais** cópias entraram, contra a lista das que mais buscam. Segundo:
    nada por submissão que custe uma lista e uma cerca (os retratos): só onde for preciso.

