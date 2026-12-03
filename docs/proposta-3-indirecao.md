# Proposta 3 — indireção total de descritores

O desenho da frente principal da CPU. Escrito em 2026-12-03 depois da leitura dos perfis da madrugada
(R2–R16), da Fase 0 da Ideia D e do código do tradutor. Convenção: [V] medido ou lido no código;
[I] inferência; [?] não sei.

---

## 1. O problema, em números

- **A CPU está saturada no total** [V]. Em todas as runs com perfil a soma de CPU ficou em 548–570 s por
  minuto (~9,3 dos 12 processadores lógicos do 3600X), fosse o fps 11,9 ou 13,9. Jogo ~4,2; camada ~5,3,
  dos quais a tradução de listas é 2,8. A 30 fps cabem ~310 ms de CPU lógica por frame; hoje são ~725
  (jogo ~310, camada ~400). Ganho de verdade = tirar trabalho, não mudar de thread.
- **A tradução é descritor** [V, perfil R16, h4]. `State::tables` = 69% inclusivo das threads de tradução;
  dentro dele `make_listed_into` 24%, `readable` 18%, `make_twinned` 13% (cria view no driver),
  `table_entry` 11%, `buffer_srv` 9%, `hash` 8%. 35% das amostras em execução estão dentro do driver da
  NVIDIA, do kernel e do runtime; ~24,7 mil "gêmeos crus" de views criados por frame.
- **O caminho fresco custa 6–8× o direto** [V, d0d]. Entrada fresca: CBV 4,5 µs, SRV cru 2,8, estruturado
  2,5, textura 4,1. Entrada direta (slot espelhado): 0,45–0,62 µs. 83% do tempo de `tables` é o fresco.
- **Por que uma tabela é fresca** [V, Fase 0 da D]: só por ter CBV 32% dos grupos; só por estar além do
  espelho 4%; pelos dois 63%. No código: `needs_snapshot = group.has_cbv || span()` (`draw.rs`).
- **O vão do heap** [V]. O heap de views do jogo tem até **1.507.328** slots. Na NVIDIA o heap visível ao
  shader é limitado a **1.000.000**; o host guarda 393.216 dinâmicos e espelha **606.783** slots do jogo.
  A run D1 (DRED) mostrou tabelas usadas nos slots ~773 mil e ~1,505 milhão: o jogo usa o topo do heap.
- **Views refeitas por lista** [V]. O cache de views do caminho fresco (`ListViews`) é por thread e por
  gravação: `views.made.get(&(recording, words))`. Cada lista refaz as views que a anterior já fez.

## 2. O que o tradutor já faz (e por que a mudança é pequena no shader)

[V] `lower.rs`: `heap_index()` calcula o **slot do jogo** de cada descritor lido (`(endereço da tabela +
deslocamento) >> 5`) e `heap_handle_at()` faz o handle por índice dinâmico no heap do host
(`ResourceDescriptorHeap[i]`, SM 6.6). Ou seja, o shader traduzido **já é bindless**, indexado pelo slot do
jogo, e depende de o heap do host espelhar o do jogo slot a slot. Já existem duas tabelas por slot que o
shader lê a cada descritor: `SLOT_STRIDES` (passo de elemento, 2^21 × 4 B) e `SLOT_BVT` (d1: cópia do host
+ deslocamento + tamanho, 2^21 × 16 B).

## 3. O mecanismo

**TVT — tabela de views por slot.** 2^21 entradas de 4 B (8 MiB), lida pelo shader como o `SLOT_STRIDES`.
`TVT[slot do jogo]` = índice, no heap do host, de uma **view persistente** igual ao descritor que o jogo
escreveu naquele slot. O shader troca `ResourceDescriptorHeap[slot]` por
`ResourceDescriptorHeap[TVT[slot]]`: uma leitura de 4 B a mais por descritor, já deduplicada por bloco
(`handles`).

**Heap do host = cache de views distintas.** Deixa de espelhar o do jogo. Cada descritor distinto (chave:
as palavras do registro + a identidade do recurso do host que ele mostra) ganha **uma** view, criada uma
vez e guardada enquanto algum slot a usa; liberada por época de GPU (só quando nenhuma submissão em voo pode
lê-la). O limite de 1.000.000 passa a valer para views **distintas**, não para slots do jogo.

**Quem escreve a TVT.**
- Slots do heap do jogo que o espelho já acompanha (sincronização do heap): no lugar de `make_at` no slot
  espelhado, procura/cria a view persistente e escreve `TVT[slot]`.
- Tabelas que hoje são frescas: a entrada não é copiada; basta `TVT[slot]` estar atual. A tabela vira
  direta: o shader recebe o slot do jogo, não um slot dinâmico.
- Escrita de 4 B alinhados (atômica para a GPU), feita antes da submissão que a lê; o índice antigo só é
  liberado na época certa. Nada de entrada de 16 B escrita em partes (o risco da BVT da d1).

**Amostradores.** O heap de amostradores visível ao shader tem 2.048 slots no D3D12. Mesma ideia (STV, tabela
por slot de amostrador do jogo → amostrador persistente distinto), se os amostradores distintos couberem
(a Fase 0 da D viu ~30 mil entradas de amostrador por frame; distintos [?]).

**Buffers.** View de buffer também é view: entra no cache como as texturas. Os CBVs continuam pela BVT da
d1 (sem view), agora também para slots do jogo, escrita na sincronização do heap — e `has_cbv` deixa de
forçar a tabela a ser fresca.

## 4. Referências que sustentam o desenho

- **Xenia (emulador de Xbox 360, backend D3D12, BSD)**: mesmo problema de modelo de ligação; memória do
  console lida crua pelos shaders e texturas por índice bindless num cache persistente de texturas, com
  o índice passado por constante. É o precedente direto.
- **vkd3d-proton (D3D12 sobre Vulkan, LGPL)**: heap de descritores tratado como memória da camada; o limite
  de ~1.000.000 views da NVIDIA é o mesmo obstáculo.
- **D3D12 SM 6.6 dynamic resources** (`ResourceDescriptorHeap`): o mecanismo que o tradutor já usa.
- **NVIDIA, Advanced API Performance: Descriptors**: tabelas grandes e persistentes; evitar criar e copiar
  descritores no caminho quente.

## 5. O censo (F0, h6/h6b, run C2 de 2026-12-03) [V]

`VICTORY_VIEW_CENSUS=1` conta os slots das tabelas frescas (todos os slots que a chave do cache de tabelas lê,
por desenho) e os descritores distintos entre eles, por tipo de registro. Mediana por frame (janelas de ~12
frames), carga "parado":

| Tipo de registro | Slots por frame | Distintos por janela | Distintos por minuto | Leitura |
|---|---|---|---|---|
| Views de recurso (texturas, SRV/UAV de objetos) | ~805 mil | **~1.900** | **~2.100** | um cache persistente de ~2 mil views cobre tudo: criar view por lista é desperdício puro |
| Constantes (CBV) | ~134 mil | ~85 mil | 0,3–0,7 milhão | endereços do anel do jogo, novos a cada desenho: **sem view**, pela BVT (d1) |
| Views de memória "placed" (buffers em memória do jogo) | ~1,0 milhão | ~414 mil | 1,7–3,4 milhões | idem: **sem view**, view crua da cópia + deslocamento (a d2/d4 da Ideia D) |

Onde as tabelas começam no heap do jogo (por frame, na fase alta): frescas ~180 mil, espalhadas por igual de
320 mil a 1,15 milhão (o anel do jogo cobre esse trecho todo); diretas ~80 mil, quase todas abaixo de 384 mil.
Aumentar o espelho (`VICTORY_DYNAMIC_SLOTS` no mínimo) levaria o vão de 606.783 para 737.855 e cobriria só
uma fatia do anel: não resolve.

**Consequência para o desenho:** dois mecanismos, um por tipo.
- Views de recurso: **TVT** (índice de uma view persistente, cache global de ~2 mil views).
- CBV e buffers placed: **BVT** (cópia do host + deslocamento + tamanho), nenhuma view; a BVT já existe (d1)
  e cobre 2^21 slots.
Com os dois, nenhuma tabela precisa ser fresca: o shader lê as tabelas pelo slot do jogo, em qualquer ponto
do anel.

## 6. Fases e critérios (combinados antes do teste)

| Fase | O que | Muda o tradutor? | Critério |
|---|---|---|---|
| **F0** (h6/h6b) | censo | não | **feito** (§5): views de recurso cabem num cache (~2 mil); CBV e placed não cabem e vão pela BVT |
| **F1a** | cache global de views de recurso (por palavras do registro + recurso do host), no lugar do cache por lista (`ListViews`): a tabela fresca copia a view persistente em vez de criá-la | não (host) | tradução por chamada −10% na mesma carga (bench `fit`) |
| **F1b** | o travamento da d1 fechado (BVT publicada por época, escrita atômica) | não (host) | 0 travamentos em 4 runs de diagnóstico com a d1 |
| **F1c** | TVT para views de recurso + BVT para buffers placed (SRV cru, estruturado, UAV de buffer: a d2/d4) atrás de `VICTORY_TVT=1`; tabelas deixam de ser frescas | **sim** (uma preparação de ~1 h, de madrugada) | tradução por chamada **−30%** a mais; GPU ≤ +5%; sem travamento em 3 runs; sem defeito visual novo grave |
| F2 | amostradores (heap de 2.048) | sim | −5–10% a mais |
| F3 | estados de recurso pelas barreiras do próprio jogo (tirar o `readable` por desenho) | não | −10% a mais [I] |

Estimativa [I] de F1–F3: **−35 a −50% da tradução** (~2,8 → ~1,5 processador), o que devolve ao jogo e à
thread de envio o equivalente a mais de um núcleo.

## 7. Riscos

- **Vida útil das views**: índice na TVT de um recurso já liberado → falha de página na GPU (a NVIDIA a
  reporta como travamento, `0x887A0006`). Liberar só por época de GPU; a d1 mostrou que este é o risco real
  (§8).
- **Views distintas demais**: resolvido pelo censo para views de recurso (~2 mil por minuto); CBV e placed
  churnam demais para view e vão pela BVT.
- **Custo de GPU** da leitura extra por descritor: medir pelos relógios da placa (`VICTORY_CARD_SPANS`).
- **Índices não uniformes** (laços de waterfall): a leitura da TVT é por lane, como a do `SLOT_STRIDES`.

## 8. O que o travamento da d1 ensina (DRED, run D1 de 2026-12-03)

[V] A build h5d com a d1 ligada travou aos ~90 s (início da cena, como sempre). O DRED parou na
`victory host list 89`, comando 126 de 321: uma execução indireta de malha (`kind 10`), pipeline
`[mesh b7a81f5b96f4ca93, pixel 43e24028d4a1faef]`. O shader de malha não tem laço nenhum (todos os desvios
vão para a frente), então não é um laço sem fim. Ele lê CBVs de duas tabelas **além do vão** (slots
~773 mil e ~1,5 milhão: frescas, servidas pela BVT da d1) e um **SRV raiz** (`user_data 11`), que no D3D12
não tem verificação de limite. [I] Leitura mais provável: num início de cena, algum CBV servido pela cópia
do host chegou com valor errado (cópia não atualizada a tempo ou entrada da BVT de outro uso), e o shader
leu o SRV raiz num deslocamento fora do buffer: falha de página. Isto entra no desenho: a TVT/BVT só pode
apontar para dados que a mesma submissão garante atualizados, com escrita atômica e liberação por época.

### 8b. A bisseção da tarde (2026-12-03, 17 runs com a d1) [V]

Placar: com a d1 servindo de fato os constant buffers, **travou em 10 de 15 runs**, sempre `0x887A0006` sem
falha de página, sempre numa execução indireta de malha (as mesmas quatro pipelines, a `9bfc2a16c35cb95b`
na maioria), entre 29 s e 4,5 min de mundo. Sem a d1: 0 em ~14. Nenhuma variante passou 4 vezes seguidas.

O que **não** é a causa (cada uma travou com a mudança aplicada):

| Hipótese | Teste | Resultado |
|---|---|---|
| cópias novas demais no início da cena | `VICTORY_MIRROR_YOUNG` | travou |
| refresh de blocos de 64 KiB por cima do que shaders escreveram | `VICTORY_MIRROR_EXACT=1` | travou |
| fila de cópia do relay correndo junto com a submissão | `VICTORY_RELAY_COPY=0` | travou |
| programas que leem o constant buffer como bytes (gêmeo nulo) | `VICTORY_MIRROR_CBV_EXCLUDE=1` | travou |
| relay / envios adiantados (sem sobreposição CPU×GPU) | `VICTORY_RELAY=0` (release) | travou |
| cópias do título dentro da submissão (a d1 lê o fim, o caminho antigo o ponto do draw) | `VICTORY_MIRROR_COPIED=0` (h9) | travou |
| constantes de dispatches que escrevem o que o draw lê | `VICTORY_MIRROR_CBV_FOR=draws` (h10) | travou (2 passes de sorte antes) |

**Resultado do teste "BVT → snapshot" (h14bd, runs MS3–MS6) [V]:** com a d1 desligada, os constant buffers
que os passos na placa trazem (~5 mil por frame) lidos pelos programas pela `SLOT_BVT` (raw view do buffer
entre passos, o deslocamento, o tamanho): **4 de 4 runs sem travar**. O caminho do tradutor pela BVT lê certo;
o defeito está nos bytes que a d1 entrega (a cópia lida ao vivo). Ressalva: ~1/3 dos constant buffers passa
por ali (o resto é preenchido na CPU e fica view).

O que sobrava antes deste teste, em ordem de suspeita [I]:

1. **O caminho do programa pela `SLOT_BVT`** (tradutor). Teste: os mesmos bytes por uma view comum da cópia
   (`VICTORY_MIRROR_CBV_VIEW=1`, h11). Só ~900 de ~15 mil constant buffers por frame começam em 256 bytes da
   cópia, então a run que passou (MV1) não decide. Falta o teste inverso: a BVT apontando para um snapshot
   (o scratch da lista), bytes do caminho antigo pelo caminho novo.
2. **Bytes que a placa escreve na cópia durante a submissão.** Quase todo constant buffer da d1 (14,4 mil
   de 14,4 mil por frame) mora numa cópia que shaders escrevem; o caminho antigo tira um snapshot no começo
   da submissão, a d1 lê ao vivo. `VICTORY_MIRROR_WRITTEN=0` (h12) desliga a d1 quase toda (sobram 18 por
   frame), então também não decide.

Consequência para a F1c: as views de buffer "placed" já leem a cópia ao vivo hoje e não travam, então o
item 2 não as ameaça; o item 1 ameaçaria, porque a F1c usa o mesmo caminho pela BVT, e o teste acima o
liberou. A d1 fica desligada, e o launcher passa a vir assim (ela vale ~+0,8–1 fps quando não trava,
R7/R10 contra R8/R13). Para religar a d1 falta achar o que muda a cópia na placa entre o começo da
submissão e o draw; quase todo constant buffer da d1 (14,4 mil de 14,4 mil por frame) mora numa cópia
que shaders escrevem.
