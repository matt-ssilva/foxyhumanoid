# h17 — o pacote da CPU

Escrito em 2026-12-04, antes de qualquer código. Convenção: [V] medido ou lido no código; [I] inferência;
[E] lido no código ou nos textos do Ryujinx/yuzu (só ideias; nenhum código copiado).

Regra desta build (roadmap §2, decisão do Matt): o paradigma inteiro numa build, cada peça atrás do seu
interruptor, desligado por padrão. Teste: tudo ligado contra tudo desligado (3+3 intercalado); depois
desligar uma peça por vez conforme for preciso, ou ao meio se algo quebrar. Cada peça falha alto, com o
lugar e o dado, na build de diagnóstico (h17d).

---

## 0. Por que este pacote

- A CPU está cheia no total: ~9,3 dos 12 processadores lógicos (lição 21). Só tirar trabalho vira fps.
- O bench (SP1, com pressão) dá ~54 ms fixos + ~4,4 ms por mil desenhos [I: reta entre 6 e 12 mil].
  A 6 mil desenhos, dois terços do frame não dependem dos desenhos.
- A parte fixa é coerência de memória: write watch 16,8 ms, conferência dos refreshes 18,5 ms, devolução
  do que os shaders escrevem ~25 ms, plano da submissão ~25 ms (lição 39) [V].
- A parte por desenho é a tradução: `State::tables` 69% das threads de tradução, 83% disso no caminho
  fresco, 6–8× o direto (proposta 3, §1) [V].

## 1. As peças

| # | Peça (analogia) | Interruptor | O que muda | Onde | Falha alto quando |
|---|---|---|---|---|---|
| **1** | **Cache novo** (censo, inventário, volta, corredor) | `VICTORY_CACHE2=1..4` | uma tabela de estado por página (64 KiB, com as partes de 4 KiB) para toda a memória do jogo: CPU sujou, GPU sujou (com a cerca), categoria (só-GPU, upload, estático, CPU-lê), a alocação dona (ponto do exe, tamanho, atributos). Níveis: **=1 só conta** (o censo; não muda nada, mede inclusive quanto a CPU lê do que a GPU escreveu, por amostragem); **=2 inventário** (sobe só as páginas que a CPU sujou; o que parou fica somente leitura e a primeira escrita gera uma falha de página); **=3 volta** (o que a GPU escreve só volta quando a CPU toca: página sem acesso, a falha espera a cerca e devolve aquele trecho; intervalo que falha todo frame vira CPU-lê e volta no lote); **=4 completo** (as cópias passam a ser servidas pelo cache novo; o antigo fica de reserva para o A/B) | módulo novo `cache2/`; ganchos em `watch.rs`, `shadow.rs`, `host.rs` (refresh, pouso, devolução), `texback.rs`, `victory-hle` xmem (alocações) | na h17d, uma cópia diverge da memória do jogo (verificação por amostragem: diz o intervalo, a página e quem escreveu por último); bytes devolvidos sob demanda diferentes dos da GPU; falhas de página por frame acima do limite |
| 2 | Armários fixos | `VICTORY_SCRATCH_FIXED=<MB>` | os blocos de scratch são criados na abertura e nunca devolvidos nem criados no meio do jogo; acabou, cai no caminho antigo e registra | `take_chunk`, `residency.rs` | um bloco criado depois do mundo carregar |
| 3 | Mensageiro, rota | `VICTORY_PLAN_REUSE=1` | o plano da submissão (passos na placa, cópias, voos) é guardado pela forma da submissão e reaproveitado quando ela se repete; conferência barata antes de usar | `host.rs` (preparação da submissão) | plano reaproveitado diferente do recalculado (a h17d calcula os dois em 1 de cada 64) |
| 4 | Tradutores, estados | `VICTORY_READY_BARRIERS=1` (F3) | o `readable` por desenho (18% das tabelas) passa a seguir as barreiras do próprio jogo em vez de conferir cada recurso | `draw.rs` (`readable`) | recurso usado num estado que a barreira do jogo não deu (conferido na h17d) |
| 5 | Tradutores, formulário pronto | `VICTORY_TVT=1` (F1c) | (a) tradutor: SRV cru, estruturado e UAV de buffer ganham o caminho pela `SLOT_BVT`, como o CBV da d1; o shader carrega os dois caminhos e a camada escolhe por slot. (b) buffers placed: entrada na BVT (view crua da cópia, deslocamento, tamanho) em vez de `make_twinned`/`buffer_srv`. (c) CBV de tabela fresca: entrada de snapshot na BVT (o caminho das MS3–MS6) sem `CreateConstantBufferView`. (d) views de recurso: cache persistente (~2 mil distintas) e a TVT por slot do jogo; as tabelas deixam de ser frescas | `victory-shader` `lower.rs` (`bvt_entry`), `descriptor/host.rs` (`make_listed_into`, `constant_at*`), `draw.rs` (`tables`) | TVT apontando para view liberada (na escrita); entrada da BVT fora da cópia |
| 6 | Funcionário na porta | depois dos números do nível 1 | decide pelo que o nível 1 mostrar: quanto tempo o laço gasta e o que ele espera. Possíveis: avisar antes o valor que ele espera; laço com `pause` no lugar do laço seco (patch local, nunca no repositório público) | — | — |

O nível 1 do cache é o censo: não é uma peça separada porque usa a mesma tabela que os níveis 2–4.
Ele não muda o comportamento (a amostragem de leitura só abre a página na falha; os dados já voltaram
pelo caminho antigo) e pode ir antes numa build de diagnóstico, sem preparação.

Só a peça 5(a) muda o tradutor, então a h17 pede uma preparação de ~1 h, uma vez. Ligar e desligar
`VICTORY_TVT` depois não pede outra, porque o shader sempre carrega os dois caminhos.

Fora da h17: F2 (amostradores por índice, muda o tradutor, ganho −5 a −10% [I]) espera o censo dos
amostradores distintos.

## 1b. Nível 1 como foi escrito (2026-12-04)

- **Tabela** (`cache2/table.rs`, Rust puro, testes em `scripts/cache2-table-test.sh`): um estado por bloco de
  64 KiB, só atômicos, peças de 256 MiB feitas no primeiro uso. Por janela (o intervalo das linhas de
  relatório): frames com escrita do jogo, frames com pouso, bytes do jogo (partes de 4 KiB), pousados,
  vindos por stream, lidos pelos refreshes, leituras do jogo depois da GPU.
- **De onde vêm as notas** (`cache2/mod.rs`): as respostas do write watch e das guardas no diário
  (`watch.rs`; as partes que nós mesmos pousamos desde a última resposta são descontadas, então só sobra a
  escrita do jogo); `landing`, `landed_beside` e `wrote` (o que a GPU escreveu, e as nossas cópias para as
  cópias de buffer do jogo); `kernel_will_write`, `kernel_writing` e `title_memory_written` (stream);
  `Shadow::take`, a cópia inteira de memória sem vigia e `merge_page_under_writes` (leitura dos refreshes);
  `XMemVirtualAlloc` no `victory-hle` (cada alocação com proteção, tipo, se é reserva para páginas físicas e
  o ponto do exe do jogo que chamou, achado na pilha).
- **Classes por bloco e janela:** só-GPU; GPU e depois lida pelo jogo; GPU e jogo; jogo na maioria dos
  frames; jogo de vez em quando; só stream; copiado sem escrita achada.
- **Relatório:** uma linha por intervalo com MB por frame de cada classe, e duas linhas com as alocações
  que mais pesam no que os níveis 2 e 3 mudariam (o pousado em blocos que o jogo nunca tocou; o lido pelos
  refreshes em blocos que o jogo escreve).
- **Amostragem de leitura** (`VICTORY_CACHE2_READS=n`, desligada por padrão): cerca de 1 em `n` blocos em
  que a GPU pousou fica sem acesso por até 4 frames (no máximo 64 de cada vez; só memória privada de
  leitura e escrita, nunca view, bloco guardado ou memória write-combined; nunca com
  `VICTORY_SAFE_COPY=0`). Qualquer acesso que falha ali devolve o bloco na hora; a leitura do jogo é
  contada. É o número que decide o nível 3.

**Risco que o estudo de hoje expôs, e que vale para o nível 3 inteiro:** o kernel não cai no nosso
tratador de falhas. Uma chamada de sistema que lê memória do jogo sem acesso (um arquivo escrito direto
dela, um envio de rede) falha em vez de gerar falha de página. O Ryujinx e o yuzu não têm esse problema
porque emulam as chamadas de sistema; nós repassamos muitas direto ao Windows. Hoje o caminho de save
(`xgamesave`) chama `kernel_will_read` antes de escrever; rede e as chamadas repassadas direto não. Antes do
nível 3: levantar as chamadas que recebem buffers do jogo para ler (ou restringir o nível 3 às classes que o
jogo nunca entrega ao kernel) e medir com a amostragem ligada.

## 1c. O que o censo mostrou (runs CC1–CC5, 2026-12-04, h17ad…h17ed, diag, carga "parado")

Por frame no mundo (médias de ~2.380 frames por run; detalhes em `learnings.md`, lição 44):

| | MB por frame | Leitura |
|---|---|---|
| Devolvido pela GPU à memória do jogo | **8,6** | confere com a linha `landed per frame` (8,0 MB) |
| …em blocos que o jogo nunca tocou | **6,5–6,7 (77%)** | o alvo do nível 3 |
| …em blocos que o jogo também escreve | 1,9–2,0 | |
| Escrito pelo jogo (achado pelo write watch e pelas guardas) | 67–84 | o lado que pesa no mensageiro |
| …em blocos escritos na maioria dos frames | 34–40 | ficam na pergunta frame a frame |
| …em blocos escritos só de vez em quando (~1.250 blocos por janela) | 31–37 | **o alvo do nível 2** |
| Lido pelos refreshes | 36–46 | |
| Vindo por stream (arquivo, DirectStorage) | 4,7–4,9 | |

Onde o que a GPU escreve e o jogo nunca toca cai (sítios estáveis entre runs; endereços não):

| Alocação (ponto do exe) | Tipo | MB/frame | O jogo lê? |
|---|---|---|---|
| title+0x5eb1fc2, 1.712 MB | reserva write-combined (views) | 3,2 | não amostrado (views ficam fora da amostragem) |
| title+0x1e1d4db, 1.339 MB | write-combined | 2,0 | **0 de 13.321 amostras** (CC5) |
| title+0x1e8649f, 194 MB | heap de 32 bits | 1,3 | não amostrado |
| title+0x1e1d186, 1.218 MB | privada | 0,1–0,2 | **sim: 107 de 776** (CC5), 69 de 841 (CC3) |

**O que isso muda no desenho:**
- **Nível 3 (volta):** começar pelas alocações medidas como nunca lidas (a write-combined de 1.339 MB),
  com a proteção de página como rede de segurança e não como pulo cego (no upstream, deixar tudo o
  que ia para memória write-combined na placa escureceu cutscenes: resultados pequenos lidos de volta). A
  alocação privada continua devolvendo. Antes de cobrir a reserva de 1.712 MB e o heap de 32 bits, a
  amostragem precisa aprender views (a mesma página física em vários endereços).
- **Nível 2 (inventário):** o maior pedaço de CPU está no lado do jogo: metade do que ele escreve está
  em blocos que passam a maior parte da janela parados. Eles saem da pergunta frame a frame e passam a
  ser vigiados por falha de página.
- Os números são de build de diagnóstico com perfil, e a amostragem de leitura custa caro (CC5 a 9,8
  fps): ela fica só no diagnóstico.

## 1d. Nível 3, primeira forma (h17f, 2026-12-04)

`VICTORY_CACHE2=3`: o que os shaders escrevem nas cópias de memória write-combined fica na placa (o
caminho do upstream, `VICTORY_WC_NO_BACK`: sem snapshot, sem comparação na placa, sem busca e sem mescla),
mas só nas alocações que o vigia consegue amostrar (nenhuma reserva de views; `VICTORY_CACHE2_LAZY_VIEWS=1`
inclui) e onde o jogo nunca foi visto lendo. O vigia é a amostragem de leitura (1 em 32 por padrão,
`VICTORY_CACHE2_READS` muda), alimentada pelos próprios intervalos deixados na placa: se o jogo for visto
lendo um bloco de uma alocação, ela volta a ter a devolução normal na hora (linha `warn` no log). Pior
caso: alguns frames de dado velho até o vigia ver. Ainda não é a devolução sob demanda (buscar na placa
na falha), que exige pedir uma cópia à GPU de dentro do tratador sem travar contra a nossa própria
submissão: fica para a segunda forma.

**Critério (escrito antes do teste):** release, A/B intercalado 3+3 com `VICTORY_CACHE2=3` contra sem
ele, mesma carga: fps a 6 mil desenhos **≥ +5%**; nenhuma alocação reativada na carga "parado" (se houver,
anotar qual); teste visual do Matt numa cutscene sem tela escura nem piscando.

**Resultado (L3A/L3B, release, 3+3):** 76,7 contra 74,6 ms a 6 mil desenhos: não passou. O vigia viu o
jogo ler 0x989a5f190 na write-combined de 1.339 MB nas três runs, a alocação voltou a ter devolução e
quase nada ficou na placa. A forma por alocação é grossa demais: um buffer lido desliga 1,3 GB. A
segunda forma precisa decidir por cópia (o intervalo de um buffer), não por alocação, e ainda assim
deixar na placa só o que o vigia nunca viu lido.

## 1e. Nível 2, primeira forma (2026-12-04)

O log da CC1 mostrou que o custo do inventário está nas guardas das views, não nas perguntas ao write
watch: por frame, ~400 blocos protegidos de novo e **20–54 ms trocando proteções** (todas as threads),
contra 11–13 ms de perguntas. A primeira forma junta dois interruptores que já existem e nunca foram
medidos neste PC: `VICTORY_GUARD_HOT=50` (o bloco escrito de novo e de novo descansa aberto 50 ms) e
`VICTORY_STORE_BESIDE=1` (a escrita do jogo num bloco guardado é feita pela outra view, sem abrir o
bloco). No upstream os dois juntos cortaram a espera pelas guardas de 8,7 para 2,5 ms e as proteções de
14,3 para 8,7 ms.

**Critério (escrito antes do teste):** release h16, A/B intercalado 3+3: fps a 6 mil desenhos **≥ +3%**;
mais um par em diagnóstico (h16d): ms trocando proteções por frame **−50%**; sem queda e sem defeito
visual novo.

**Resultado (L2A/L2B):** inválido. Os dois interruptores já estão na lista padrão do launcher desde 28/11
(lição 45), então as oito runs tiveram a mesma configuração (A 74,8 e "B" 75,9 ms: é o ruído). Os
20–54 ms trocando proteções e os ~400 blocos refeitos por frame da CC1 já são **com** eles ligados. Pela
mesma lista, `VICTORY_WC_NO_BACK=1` (`MIN_KB=1024`) já deixava na placa as cópias write-combined de 1 MB
ou mais: o nível 3 da h17f só acrescentou as menores, as que o jogo lê.

**O que sobra, e pede código novo:**
- **Guardas das views (nível 2 de verdade):** ~400 blocos protegidos de novo por frame, 20–54 ms de
  proteções, mesmo com o descanso de 50 ms e as escritas feitas pela outra view. Próximo passo: medir por
  bloco (o censo já sabe quais blocos o jogo escreve na maioria dos frames) quanto da troca vem de blocos
  que voltam a abrir logo depois, e deixá-los abertos de vez enquanto forem quentes, com o refresh
  comparando palavra a palavra o que sobe.
- **Devolução fora da write-combined grande (nível 3 de verdade):** os 8,6 MB por frame vêm de cópias
  comuns e das write-combined pequenas, que o jogo lê. Só a devolução sob demanda (buscar na placa quando a
  CPU toca, por cópia) tira isso com segurança.

## 1f. Nível 2 de verdade: guardas descansando por frames (h17g, 2026-12-04)

O que a CC1 e a L2 mostraram juntas: com `VICTORY_GUARD_HOT=50` e `VICTORY_STORE_BESIDE=1` já ligados por
padrão, ~400 blocos de views ainda são protegidos de novo por frame. O motivo está na unidade: o descanso
de 50 ms foi medido no upstream a ~60 fps (16 ms por frame) e aqui um frame leva ~77 ms; o bloco que o
jogo escreve todo frame termina o descanso antes do frame seguinte, é protegido, falha e abre de novo.

`VICTORY_GUARD_FRAMES=<n>` (novo; confirmado fora da lista padrão do launcher): o bloco aberto por uma
falha no frame da sua guarda ou no seguinte descansa aberto por frames, um descanso que dobra a cada vez
que isso se repete (2, 4, 8… até `n`) e volta a zero quando o bloco fica limpo por mais que o dobro do
descanso. Enquanto descansa, conta como escrito a cada pergunta (a regra que já valia para `rest` e
`hot`): nada se perde, ele é copiado a cada refresh que o pega, sem falha e sem troca de proteção. A
regra está em `cache2/table.rs` (`next_rest`), com testes. Uma linha nova no log diz, por frame, quantos
blocos foram abertos, quantos no frame da guarda ou no seguinte, quantas proteções foram poupadas e
quantos blocos descansam.

**Critério (escrito antes do teste):** release h17g, A/B intercalado 3+3, `VICTORY_GUARD_FRAMES=32` contra
sem ele: fps a 6 mil desenhos **≥ +3%** (o ruído entre médias de 3 runs iguais foi 1,5%, L2A/L2B); mais
um par em diagnóstico (h17gd): blocos protegidos de novo por frame e ms trocando proteções **−50%**; sem
queda, sem defeito visual novo. O risco conhecido: blocos descansando são copiados a cada refresh que os
pega; se isso custar mais que a troca de proteções, o refresh sobe e o critério de fps decide.

**Resultado (G2A/G2B, release, 3+3):** reprovado com folga: **4,19 contra 13,30 fps** a 6 mil desenhos
(238,9 contra 75,2 ms; −68%). As seis runs terminaram pela reprodução, sem queda. O bloco que descansa
aberto é copiado a cada refresh que o pega, e um frame tem ~65 flushes que perguntam pelos mesmos
blocos: 36–39 mil proteções poupadas por frame viraram cópias, e o refresh da thread de envio foi de
13,4–13,6 para 104–111 ms por frame (médias por run na fase de mundo). Só ~13 dos 80–93 blocos abertos
por frame eram reaberturas logo depois da guarda.

**O par em diagnóstico (G2DA/G2DB, h17gd, fase de mundo):**

| Por frame | G2DA (`GUARD_FRAMES=32`) | G2DB (base) | Mudança |
|---|---|---|---|
| fps a 6 mil desenhos (diag) | 4,03 | 13,25 | −70% |
| blocos protegidos de novo | 185 | 407 | **−55%** |
| ms trocando proteções (todas as threads) | 6,6 | 37,6 | **−82%** |
| ms esperando as guardas | 11,5 | 5,0 | +130% |
| refreshes da thread de envio | 112,8 ms | 14,8 ms | **+98 ms** |
| blocos descansando abertos | 514 | — | |

A parte de proteção do critério passou (−55% e −82%), mas o líquido foi contra: o nível poupou ~31 ms
espalhados pelas threads e pôs ~98 ms no caminho da thread de envio, que é o que segura o frame.
Lição 46: a guarda por frame é o preço de saber se o jogo escreveu entre duas submissões.

**O que fica para o nível 2:** na base, cada proteção custa **~92 µs** (37,6 ms em 407 blocos), caro
demais para uma chamada que só muda a proteção de 64 KiB. O preço provável é a limpeza do TLB em todos os
processadores que rodam threads do jogo, uma por chamada. Então o próximo desenho do nível 2 é baratear
cada troca, não deixar de proteger: juntar os blocos vizinhos numa só chamada (uma limpeza para vários
blocos) e tirar as views apelidadas do caminho. Isso tem de ser medido antes de ser codado: quantos dos
407 blocos têm vizinho protegido na mesma pergunta.

## 1g. Nível 3 de verdade: devolução sob demanda por cópia (desenho, 2026-12-04)

Escrito antes do código. Interruptor novo `VICTORY_LAZY_BACK=1`, desligado por padrão. Conferido que o
nome não existe no código nem no cabeçalho `switches:` do último log (lição 45).

**Por que (G2DB, base em diagnóstico, fase de mundo, por frame) [V]:**
- 16,6 MB buscados na placa, **11,2 MB deles de memória write-combined**; 430 pedaços pousados, 6,9 MB
  com algum byte novo.
- As cópias que mais buscam são write-combined pequenas que o jogo nunca escreve:
  0x141ba90000 e 0x141b910000 (1,03 MB cada), 0x95f176ed0 (0,82 MB), 0x95f2461d0 (0,72 MB), todas com 0
  MB subindo.
- A thread da volta passa **31,3 ms pousando**. A mescla soma 12,7 ms nas threads de pouso, e gravar
  as listas de leitura de volta leva mais 14,2 ms.
- Na placa entram as passadas de hash e comparação dessas cópias. A placa fica ocupada 86–94% do frame.

São exatamente as cópias de menos de 1 MB que a primeira forma (h17f) deixou na placa. Ela não pôde
ficar porque o jogo leu uma delas (0x989a5f190), e a decisão por alocação desligou 1,3 GB. As de 1 MB
ou mais já ficam na placa sem volta nenhuma (`VICTORY_WC_NO_BACK=1`, padrão).

**O modelo:** a faixa preguiçosa é o caminho de hoje com o pouso adiado até alguém tocar. Para a cópia,
a escrita dos shaders continua "em voo": a faixa fica declarada em `Flights`, então o estágio 2
(`merge_under_writes`) trata uma escrita do jogo como trata hoje uma escrita sob voo. A diferença é que
a submissão não faz comparação, busca nem pouso dessa faixa: a placa guarda a verdade, e as páginas da
faixa na memória do jogo ficam **sem acesso**. Quando alguém toca, a faixa volta exatamente como o
relay a pousaria: os bytes de agora contra a referência, que é o lado da CPU da cópia (`merge_piece`).
Um byte que só o jogo mudou continua do jogo, e um byte que a placa mudou vai para a memória do jogo e
para a referência.

**Quem entra (primeira etapa):** cópias na placa (`carded`) com memória write-combined, sem view nem
reserva de páginas físicas, que nenhuma outra cópia viva ou textura cobre, com até 16 MB declarados. Só
as páginas de 4 KiB inteiras dentro da faixa ficam sem acesso; as pontas que dividem página com
memória de fora seguem o caminho de hoje. Cópia que o jogo tocou passa a devolver como hoje, com um
descanso que dobra (2, 4, 8… até 256 frames, a regra `next_rest`). Depois do descanso ela tenta de
novo.

**Os casos difíceis, e o que cada um faz:**

1. **O jogo lê depois de saber que a escrita terminou** (o relay já avisou a cerca ou a escrita de fim
   de pipe). É o caso normal. A falha de página espera o serviço de volta e recebe os bytes exatos da
   última escrita avisada. Espera sem limite: a escrita já terminou na placa, então só falta a cópia.
2. **Duas escritas seguidas na mesma faixa sem ninguém ler.** A escrita N+1 vai sobrescrever na placa o
   que N deixou, e o jogo pode ler o resultado de N depois do aviso de N e antes do de N+1. Hoje a busca
   logo depois das listas de N guarda esse retrato. Aqui, quando N+1 declara uma faixa ainda preguiçosa,
   a lista de sincronia de N+1 (que roda antes das listas dela, depois de N na fila) copia a faixa para
   um **retrato na própria placa**. São dois por cópia, alternados, e uma cópia de placa para placa de 1
   MB leva microssegundos. Uma cerca nova logo depois da lista de sincronia diz quando o retrato está
   pronto. A volta busca do retrato da última escrita avisada, se uma escrita posterior já começou, e
   da cópia na placa se não começou.
3. **O jogo lê antes do aviso** (corrida, ou dado vizinho na mesma página). No console ele leria o que
   estiver lá. Aqui a falha espera a escrita terminar, com limite de 2 s. Se o limite estoura (a escrita
   espera algo que a própria thread faria), a build de diagnóstico para alto, com o endereço, a cópia e
   a escrita. A release devolve a página como está e marca a faixa para comparar na cabeça da próxima
   lista de sincronia, antes de qualquer envio. É a comparação de hoje, um passo atrasada, então nada
   que o jogo escreva nesse meio se perde.
4. **Nosso código e o kernel.** Todo caminho nosso que escreve na memória do jogo, ou no lado da CPU de
   uma cópia, devolve a faixa antes:
   - cópias no lugar (`placed_copy`), passos que leem memória do jogo sob voo (ponto 2 de `late`);
   - `kernel_writing`, `kernel_will_write`, `kernel_will_read`;
   - ganchos novos em `WriteFile`, `fwrite`, `send`, `sendto`, `WSASend`, que hoje vão direto ao Windows;
     o kernel não cai no nosso tratador.
   - Cópia liberada, ou sumindo na varredura: devolve antes. Memória do jogo liberada: esquece a faixa,
     sem devolver.

   Uma falha nossa numa faixa preguiçosa que nenhuma dessas verificações pegou é um caminho esquecido.
   Na cópia segura ela cai na saída de falha; na build de diagnóstico é erro alto, com o lugar.

**O serviço de volta:** uma thread própria com fila de cópia, alocador, lista, buffer de leitura de volta
e cerca próprios. Buffers no D3D12 podem ser lidos por várias filas ao mesmo tempo enquanto uma outra
escreve, e voltam ao estado comum quando a execução termina (fontes abaixo), e os bytes lidos aqui não
são os que uma escrita posterior está escrevendo, pelo caso 2. O serviço não pega a trava de submissão:
a falha de um thread do jogo nunca espera a nossa thread de envio. Pega só a trava de mescla da cópia,
como o relay.

**Linhas novas no log (por frame):**
- faixas que ficaram na placa e MB que deixaram de ser comparados e buscados;
- retratos feitos;
- voltas sob demanda, por quem (código do jogo, gancho de kernel, caminho nosso) e por fonte (placa,
  retrato), com o tempo médio e o maior;
- faixas promovidas a devolver como hoje, e quantas voltaram a ficar na placa;
- limites estourados.

**Critério (escrito antes do teste):**
- **Release h17h, A/B intercalado 3+3**, `VICTORY_LAZY_BACK=1` contra sem ele: fps a 6 mil desenhos
  **≥ +3%** (o ruído entre médias de 3 runs iguais foi 1,5%). As seis runs terminam pela reprodução.
- **Par em diagnóstico (h17hd):**
  - MB buscados por frame (linha de tráfego) **−40%**;
  - pouso da thread da volta **−30%**;
  - pedaços comparados por frame **−30%**;
  - no máximo **30 voltas sob demanda por frame**, nenhuma de caminho nosso e nenhum limite estourado.
- Teste visual do Matt numa cutscene e no HUD, só se o fps passar.

**Ordem do código:**
1. O estado por faixa (escritas, avisos, retratos, descanso), em Rust puro com testes, como o `table.rs`.
2. A proteção por página de 4 KiB e o tratador: um mapa de bits próprio, sem mexer nos blocos de 64 KiB
   das guardas e da amostragem.
3. O serviço de volta (fila de cópia, cerca, buffer de leitura de volta).
4. Os ganchos:
   - `card_record`: faixa fica na placa, retrato na lista de sincronia, cerca depois dela;
   - relay: aviso sem pouso e `Flights` mantido;
   - as verificações do caso 4 e os ganchos de kernel no `victory-hle`.
5. As linhas do log, depois as builds h17h e h17hd, com o SHA-256 conferido. Sem preparação: nada no
   tradutor muda.

**Resultado (LZA/LZB release 3+3, LZDA/LZDB diagnóstico, h17h/h17hd):** reprovado, **8,0 contra 13,5 fps**
a 6 mil desenhos (−40%). Nenhuma queda, e nenhuma volta pelo código do jogo. No par em diagnóstico:
- as cópias que mais buscam (0x171ba90000 e 0x171b910000+0xff000) **não entraram**; os MB buscados caíram
  só 7% e o pouso não mudou (28,1 ms). Entraram ~27 cópias, com 5 MB declarados por frame, que quase não
  eram buscadas;
- o custo apareceu inteiro: ~30 retratos por frame, cada um uma lista e uma cerca, levaram o trecho de
  cópias na placa da thread de envio de 6,3 para 22,1 ms. Uma volta por frame vinda de caminho nosso
  (cópia segura, página 0x992adc000) prende a submissão seguinte até a placa rodar a última escrita;
- a thread de envio foi de 63 para 128 ms por frame, e a placa ficou ociosa 56 contra 18 ms.

Lição 47. Para uma segunda tentativa:
- saber por que as cópias grandes ficaram de fora (memória dividida com outro buffer? `alone` conta
  buffers colocados sobre a mesma memória);
- logar quais cópias entram;
- tirar os retratos do caminho comum;
- achar o caminho nosso que lê a página.

O interruptor fica desligado e não vai para o launcher.

**Run de diagnóstico LZX1 (h17id, 2026-12-04): por que as cópias grandes ficaram de fora.**
- Das 1.493 cópias declaradas pela primeira vez, 1.180 passaram pela regra de entrada, 259 tinham a
  memória dividida com outro buffer e 54 não eram write-combined.
- As duas que mais buscam (0x171ba90000 e 0x171b910000+0xff000) passaram pela regra, mas a proteção foi
  recusada nas 75 tentativas: a memória delas é **mapeada** (`MEM_MAPPED`, páginas físicas em views) e
  já está somente leitura pelas guardas das views (`PAGE_READONLY`). O nível 3 só aceita memória
  privada, porque uma view tem outros endereços para a mesma página.
- 0x95f176ed0 e 0x95f2461d0 têm a memória dividida: um buffer e uma cópia por endereço.

O que mais busca está em views. É o mesmo que o censo já tinha apontado (a reserva write-combined de
views, 3,2 MB por frame, §1c). Para entrar ali, o nível 3 precisaria tirar o acesso de todas as views
de cada página física, dentro do esquema das guardas das views, que trabalha por bloco de 64 KiB. É um
trabalho maior, e o ganho estimado continua em +3% a +8%. A pilha do caminho nosso que lê a página
não saiu: capturada de dentro do tratador, ela para no despachante de exceções e só mostra o próprio
tratador. Achar esse caminho pede desenrolar a pilha a partir do contexto da falha.

## 1h. F1c: tradutor pela tabela por slot (desenho, 2026-12-04)

Escrito antes do código. Peça 5 do §1. É a próxima por decisão do Matt; o nível 3 fica para depois (roteiro).

**Por que [V]:**
- A tradução custa ~6,2 µs por chamada e ~310 ms por frame somando todas as threads (bench das runs LZB).
- `State::tables` responde por 69% das threads de tradução, e 83% disso está no caminho fresco
  (proposta 3, §1).
- Por frame, o host faz **15.792 gêmeos crus** de views de buffer (`VICTORY_RAW_VIEWS`) e cria uma view a
  cada tabela fresca (`make_twinned`, `buffer_srv`, `CreateConstantBufferView`).
- O tradutor já sabe ler um constant buffer de tabela pela `SLOT_BVT`: view crua da cópia, deslocamento
  e tamanho, com `VICTORY_MIRROR=1`, que é padrão. Esse caminho foi validado em 4 de 4 runs sem travar
  (MS3–MS6). O travamento da d1 vinha dos bytes lidos ao vivo, não do caminho.

**O interruptor:** `VICTORY_TVT=1`, desligado por padrão. Ele entra na tradução e na chave do cache, como o
`mirror`. Todas as mudanças do tradutor vão juntas, numa preparação só de ~1 h. Depois disso, o que cada
parte faz é decidido pelo host, em tempo de execução, por subinterruptores sem preparação nova:
`VICTORY_TVT_BUFFERS`, `VICTORY_TVT_CBV`, `VICTORY_TVT_VIEWS`. Entrada zerada quer dizer o caminho de
hoje, então o mesmo shader roda com qualquer combinação.

**Tradutor (`victory-shader`, `lower.rs`), com `tvt()`:**
1. **Buffers crus e estruturados de tabela** (tipo DXIL 11, leitura e escrita; os estruturados já viram
   crus, índice vezes passo):
   - a entrada da `SLOT_BVT` passa a ser lida para eles também (`bvt_entry` deixa de ser só de CBV);
   - se o dword 0 não for zero, a leitura usa o handle da view crua da cópia (dword 0) e a escrita a
     view crua de escrita (dword 3, hoje reservado), com o endereço mais o início (dword 1) e o limite
     no tamanho (dword 2);
   - fora do limite, a leitura dá zero e a escrita é descartada, como numa view crua do D3D12;
   - dword 0 zerado: o gêmeo cru de hoje.

   Views tipadas de buffer continuam views, porque têm conversão de formato.
2. **Views de recurso de tabela (texturas):** o índice no heap vira `TVT[slot do jogo]` quando a entrada
   não é zero, e o slot de hoje quando é. A TVT é uma tabela nova de 2^21 entradas de 4 B, numa SRV raiz
   nova como a `SLOT_STRIDES` (uma leitura a mais por descritor, deduplicada por bloco como os
   `handles`). Amostradores ficam como estão; a F2 espera o censo.

**Host (`victory-gpu`):**
- **(a)+(b) `VICTORY_TVT_BUFFERS`:** ao montar a tabela, uma SRV ou UAV de buffer cuja memória está numa
  cópia do host escreve a entrada da BVT, sem gêmeo nem view:
  - a view crua de leitura e a de escrita da cópia são feitas uma vez por cópia (`copy_view`);
  - a função nova `mirror_buffer` generaliza a `mirror_constant`: dwords 1–3 primeiro, o dword 0 por
    último.
- **(c) `VICTORY_TVT_CBV`:** o constant buffer de tabela fresca vai pela entrada de retrato
  (`snap_entry`, o caminho validado), mas sem criar a view antes.
- **(d) `VICTORY_TVT_VIEWS`:**
  - um cache persistente de views distintas, com chave nas palavras do registro e na identidade do
    recurso do host (~2 mil, F0), liberado por época de GPU;
  - a TVT escrita na sincronização do heap e nas tabelas: 4 B alinhados, antes da submissão que lê;
  - a tabela deixa de ser fresca quando todas as entradas dela vão pela TVT ou pela BVT.

**O cuidado da d1:** só vai pela BVT um buffer que a cópia já entrega ao vivo hoje. As views de buffer
"placed" já leem a cópia ao vivo e não travam. Constant buffers só pelo retrato. A cópia fica viva pela
lista enquanto a submissão roda, e os slots dinâmicos são exclusivos até ela terminar, como na
`mirror_constant`.

**Critério (escrito antes do teste):**
- **Release, 3+3 intercalado:** tudo do F1c ligado contra desligado, na mesma build, com tradução por
  chamada **−30%** e placa no máximo **+5%** (ociosa e ocupada pela linha do relógio da placa).
- **Estabilidade:** nenhum travamento em 3 runs.
- **Visual:** nenhum defeito grave novo; o Matt olha HUD, personagem e uma cutscene.
- **Par em diagnóstico:**
  - gêmeos crus por frame **−80%**;
  - views criadas por tabela fresca **−80%**;
  - entradas de BVT e TVT escritas por frame, e as que caíram no caminho de hoje.
- **Se não passar:** desligar uma parte por vez (BUFFERS, CBV, VIEWS) para achar qual pesa.

**Ordem do código:**
1. O tradutor, com testes aqui: os testes de `lower.rs` com o `tvt` forçado, como os do `mirror`, e a
   validação dos shaders.
2. Host (a)+(b), depois (c), depois (d).
3. As linhas do log.
4. Builds h18 e h18d, com o SHA conferido. A preparação de ~1 h roda de madrugada, uma vez, e o A/B vem
   depois.

**Leitura do código antes de codar (2026-12-04, à noite) [V]:**
- **O tradutor tem 13 caminhos de acesso a buffer de tabela** em `lower.rs` (crus, estruturados de
  passo 4+, abaixo de dword com atômicos, atômicos, cmpswap, tipados), cada um pedindo o handle com
  `handle(site, src, false, (11|u, …))` ou `(12|u, stride)`. O desvio pela BVT precisa entrar em todos que
  usam visão crua, com o deslocamento e o limite, e os estruturados (tipo 12) precisam virar crus pelo
  caminho da BVT. Não é uma troca num lugar só. Cada caminho ganha um teste com o `tvt` forçado antes da
  build, porque um erro custa uma preparação de ~1 h.
- **O atalho de host só para o (c), sem preparação, tem um furo.** Trocar o `CreateConstantBufferView`
  das tabelas frescas pela entrada da BVT deixaria o slot sem view. Só os loads de tabela que não são
  "waterfall" (`bvt_entry` recusa os por lane) leem a BVT; um load por lane, ou por índice no heap, leria
  o slot vazio. A d1 (`mirror_constant`) faz justamente isso, e o travamento dela nunca foi explicado:
  fica anotado como suspeita nova para a d1. O MS3–MS6, que passou, criava a view **e** escrevia a
  entrada. Então o (c) só pode deixar de criar a view se o tradutor passar a ler a BVT também nos loads
  por lane (ou se esses loads forem contados e forem zero).
- **Consequência para a ordem:** o tradutor vem primeiro, completo (os 13 caminhos, o load por lane da
  BVT e a TVT), com testes aqui. Depois o host. Nenhuma build vai ao PC antes disso.

**Tradutor, passo 1 (2026-12-04, commit deste registro):**
- `tvt()` (`VICTORY_TVT=1`) está feito. A entrada da `SLOT_BVT` passou a ser lida com 4 dwords (o quarto
  só com o interruptor).
- `route()` está feito: escolhe a view crua da cópia (dword 0 para ler, dword 3 para escrever) ou o
  slot de hoje, soma o início e manda para fora da view o que passa do tamanho.
- Ligado nos caminhos principais: leitura e escrita cruas, com e sem índice, e os estruturados (viram
  crus no caminho da BVT).
- Testes: um novo (escrita por tabela só lê a BVT com o interruptor; sem ele, a tradução é a mesma de
  antes) e os 207 do tradutor passando.

**Falta no tradutor:**
- os caminhos abaixo de dword e atômicos (`atomicBinOp`, `atomicCompareExchange`) e o
  `format_load`;
- os loads por lane (waterfall) e os descritores escolhidos por fluxo (Phi, Select);
- a TVT das texturas;
- um sinal por shader, que o host lê, dizendo que todo acesso a buffer de tabela passa pela BVT. Sem
  esse sinal o host não pode deixar de criar a view do slot.

## 2. O paralelo com Ryujinx e yuzu [E]

| Peça | O que eles fazem | O que usamos |
|---|---|---|
| Volta (B1) | Ryujinx: a escrita da GPU só é anotada numa lista de intervalos modificados, com o número da sincronia; nada volta na hora. No ponto de sincronia a devolução é "armada" como ação de acesso na página, e só roda quando o jogo toca aquelas páginas: espera a sincronia, devolve os trechos que se sobrepõem, alinhados à página. | o desenho do B1: lista de intervalos com cerca, devolução por falha, alinhada à página |
| Volta (B1) | Ryujinx (PR 6794): devolução preventiva de páginas que costumam ser lidas, para a leitura sair mais rápido; com o pendente "tirar a página da devolução preventiva se não for lida depois de N cópias". | a promoção a "CPU-lê" e a volta a preguiçoso quando para de ser lida |
| Volta (B1) | Ryujinx (PR 2971): escrita da CPU num trecho que a GPU modificou e ainda não devolveu é tratada como corrida; "a GPU sempre ganha", e o dado da CPU é ignorado até a devolução. | com página sem acesso a escrita da CPU também falha: devolvemos o da GPU antes e deixamos a escrita seguir (ordem do console) |
| Inventário (E1) | yuzu: estado por página de 4 KiB em vetores de bits (CPU modificou, GPU modificou); só as páginas modificadas sobem (1 byte mudado num buffer de 512 KiB sobe 4 KiB). Ryujinx: buffers acima de 4 KiB com rastreio por região, abaixo com um só; trechos sujos juntados se o vão for menor que uma página. | o resumo por página no lugar da conferência cópia a cópia; granularidade por tamanho da cópia |
| Inventário (E1) | yuzu: escritas da CPU em páginas que a GPU está usando ficam "em cache" até a lista de comandos terminar (corrigiu geometria piscando). | ideia guardada para a corrida da d1 |
| Tradutores (F1c) | Ryujinx: o pool de texturas guarda o objeto do host por índice do descritor e só relê entradas quando o rastreio de memória vê a CPU escrever o pool; um cache de descritores com comparação larga deixa a invalidação barata. yuzu: textura escrita pela CPU fica marcada como suja, não é removida, e as views ficam em cache. | a TVT: view persistente por slot do jogo, refeita só quando o jogo escreve aquele slot |
| Rota | — (a submissão deles é outra) | — |
| Porta | eles interceptam as esperas porque traduzem o código da CPU; nós rodamos o código do jogo direto | só a forma de sinalizar a sincronia |

Lição de processo deles que vale para nós: o ganho grande do yuzu veio de reescrever o cache de buffers
inteiro (até 84% na RTX 3070 em OpenGL, no texto do lançamento), e não de ajustes pequenos.

## 3. Critérios (escritos antes do teste)

**O pacote, tudo ligado contra tudo desligado (3+3 intercalado, release, mesma carga):**
- fps a 6 mil desenhos: média **≥ +15%**;
- nenhum travamento em 3 runs; nenhum defeito visual novo grave (o Matt olha);
- CPU do processo (linha `process:`) menor.

**Cada peça, quando for preciso decidir (desligando uma por vez):**

| Peça | Critério |
|---|---|
| Armários | nenhum bloco criado depois do mundo carregar; kernel das threads de tradução ≤ 2% |
| Cache novo =2 (inventário) | write watch + conferência por frame **−50%** |
| Cache novo =3 (volta) | devolução por frame **−50%**; falhas de página por frame ≤ 200 |
| Cache novo =4 | não pior que =3 em fps; preparo da thread de envio menor |
| Rota | preparo do plano por frame **−50%** |
| Estados (F3) | `readable` por chamada **−50%** |
| Formulário pronto (F1c) | tradução por chamada **−30%**; GPU ≤ +5% |

Peça que não bater o seu critério e não pesar no pacote é desligada e vai para os descartes com o número.

## 4. Ordem do código

1. Cache novo, nível 1 (o censo). Pode ir ao PC antes, numa h17d só com ele (sem preparação).
2. Cache novo, níveis 2 e 3 (inventário e volta): o primeiro ganho de fps para testar.
3. Cache novo, nível 4.
4. Armários.
5. Rota.
6. Estados (F3).
7. Formulário pronto (F1c): o tradutor primeiro, testado aqui (testes e validação dos shaders), antes de ir
   ao PC.
8. Porta, pelo que o nível 1 mostrar.
9. h17 e h17d, SHA-256 conferido, preparação de ~1 h, A/B.

## Fontes

- Ryujinx `Buffer.cs` (1.1.1235): https://git.dawidpotocki.com/mirror/ryujinx/plain/src/Ryujinx.Graphics.Gpu/Memory/Buffer.cs?h=1.1.1235
- Ryujinx PR 2971 (devolução de texturas por sincronia, "a GPU sempre ganha"): https://github.com/Ryujinx/Ryujinx/pull/2971
- Ryujinx PR 6794 (devolução preventiva): https://bytes.keithhacks.cyou/etc/ryujinx-mirror/commits/commit/b45a81458a0b48acd519ce280c7b8f3970e0ffed/src?page=2
- Ryujinx `TexturePool.cs` / `Pool.cs`: https://git.dawidpotocki.com/mirror/ryujinx/plain/Ryujinx.Graphics.Gpu/Image/TexturePool.cs?h=1.1.711
- Ryujinx "descriptor cache for faster pool invalidation" (#1977): https://bytes.keithhacks.cyou/etc/ryujinx-mirror/commits/commit/c805542b29975b0d9bf3ea324526f62cfe4331bf/Ryujinx.Graphics.Gpu/Image
- yuzu, Buffer Cache Rewrite: https://yuzu-mirror.github.io/entry/yuzu-bcr
- yuzu, "buffer_base: Add support for cached CPU writes": https://forge.k3s.fr/mirrors/suyu/commit/9d8ca6cc4a6994e2fd7bf1628fee8615a45d2e45.patch
- D3D12, uso simultâneo de buffers entre filas e decaimento ao estado comum: https://devblogs.microsoft.com/directx/a-look-inside-d3d12-resource-state-barriers/ e https://learn.microsoft.com/en-us/windows-hardware/drivers/display/enhanced-barriers
