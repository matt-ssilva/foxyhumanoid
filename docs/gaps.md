# foxyhumanoid — leitura fria dos gaps (fase 2.1)

O que falta para 30 fps, lido a frio: as contas, o que já está no código esperando medição, o que
muda sem programar, as mudanças estruturais (inclusive trocar partes inteiras da camada) e os gaps
de processo. Cada item traz evidência, efeito esperado, custo e **o teste que decide**. A fase 3
consome a lista do §7 em ordem.

v1, 2026-12-03, antes da primeira run da h1; §0 acrescentado depois da madrugada de testes automáticos (R1–R13).
Convenção: [V] medido ou lido no código; [I] inferência; [?] não sei.

---

## 0. O que a madrugada de 2026-12-03 mudou (carga "parado", `learnings.md` §1.2b)

- **Referência medida:** ~11,5–11,9 fps na fase baixa (~7 mil desenhos/frame), ~9,2 fps na alta (~12,5 mil).
- **DLSS Performance: +16–18%** (13,7–13,9 fps; reproduzido em R7 e R10). É configuração, não código.
- **A d1 troca CPU por GPU** (~10 ms de GPU a mais, ~7 ms a menos na thread de envio): neutra sem DLSS, +1 fps com
  DLSS. Mas **trava a GPU em ~1 de cada 3 runs** (3 em 9; 0 em 3 sem ela). Antes de qualquer coisa nova sobre a d1,
  fechar esse travamento (§5 do doc do foxydillo: build `diag` + `VICTORY_D3D12_DEBUG=1`).
- **C1 descartado** (R3): as entradas sem nome são lidas, e pular a marca de "slot de tabela" desencadeia o
  reprocessamento das texturas escolhidas por índice (518 ms/frame na thread de envio).
- **E2 feito e neutro** (h3, `VICTORY_APU_ASYNC`): a thread de áudio do jogo caiu de 79% para 62%, sem ganho de fps:
  o áudio não está no caminho crítico.
- **Nenhum estágio está saturado** (perfil da R5): tradução ~61%, envio ~49%, thread principal do jogo ~62%, placa
  ~61 ms + ~21 ms ociosa por frame. O frame é uma **cadeia de esperas**: o próximo ganho grande vem de encurtar a
  cadeia (a placa ociosa esperando submissões, o S1 de fila assíncrona, submissões mais cedo), não de cortar CPU num
  ponto só. Por isso o S1 sobe na ordem, logo depois de fechar o travamento da d1.

## 0b. O que o estudo do dia 2026-12-03 corrigiu

- **A CPU está saturada no total** (~9,3 de 12 processadores lógicos em toda run, qualquer fps): a leitura
  "cadeia de esperas" do §0 estava errada. 30 fps no 3600X pedem a camada a ~1/4 do custo de hoje.
- **Escrita direta na VRAM existe no Windows 10** pelo NVAPI (`VICTORY_CVV`, h5). Mas o driver só mostra
  224 MB visíveis pela CPU: o ReBAR não vale para o exe. Linhas de `VICTORY_WC_BAR`/`SEND_BAR` deixam de ser
  "fora" e passam a "pendentes do ReBAR".
- **A placa-mãe (A520) é PCIe 3.0**: os ~340 MB/frame em cada sentido do Nsight virariam ~10 GB/s a 30 fps,
  o teto do slot. B1 deixa de ser opcional.
- **S3 (Ideia E) descartado**: o bitcode original foi removido de todos os shaders (`NOBC`).
- **C1/C2/C3 viram a proposta 3** (`proposta-3-indirecao.md`): o censo mostrou o caminho (views de recurso
  num cache de ~2 mil; CBV e buffers placed pela BVT).

## 1. As contas até 30 fps

30 fps = **33,3 ms por frame**. O frame só cai quando todas as faixas abaixo cabem nele; o jogo
espera 13–25 ms por frame no present [V], então o limite somos nós, não a CPU do próprio jogo.

| Faixa | Hoje | Para 30 fps | Corte |
|---|---|---|---|
| GPU (relógios da placa) | 54 ms (perf11) a 69–72 ms (casa, medida1/2) [V] | ≤ 30 ms | −45 a −58% |
| Thread de envio | ~70 ms de trabalho por frame (perf14) [V] | ≤ 30 ms | −57% |
| Tradução de listas | ~430 ms de CPU por frame em 5 threads (~86 ms de parede por thread) [V] | ≤ 30 ms por thread, ≤ ~150 ms no total | −65% |
| Barramento PCIe | ~340 MB por frame em cada sentido (Nsight, perf11) [V] | a 30 fps seriam ~10 GB/s em cada sentido | cortar ≥ 2/3 [I] |

Leitura:

- **Nenhuma alavanca sozinha chega lá.** A d1, a maior até agora, tirou ~12% do frame. Os 30 fps
  pedem uma pilha de ganhos nas quatro faixas ao mesmo tempo.
- **A GPU não está limitada por pixel nem por shader**: a frente dela fica parada esperando
  esvaziar (WFI) em 47% do frame, com os SMs a 16% e ~670 trocas de subcanal [V]. O ganho está em
  sobrepor trabalho (fila assíncrona) e tirar cópias da fila de desenho, não em resolução.
- **A CPU é um Ryzen 5 3600X** (6 núcleos, dois CCX de 3 núcleos e 16 MB de L3 cada): o jogo já
  ocupa ~4,2 núcleos [V]. Os 5 threads de tradução, o de envio e o de submissão disputam o resto.
  Esta é a restrição mais apertada do projeto.
- Referências externas, em outro hardware: o upstream foi testado num RTX 4070 SUPER com Ryzen 7
  7800X3D; um fork do XCL (projeto paralelo, §5) relata "still about 5 fps" na build 16
  (2026-11-26). Não achei relato público de 30 fps num jogo de Series rodando assim [?].

---

## 2. Já está no código, falta ligar e medir (sem programar)

O código tem 499 interruptores `VICTORY_*`. Estes servem à meta e nunca foram medidos no PC do
Matt:

| Item | O que é [V] | Por que aqui | Teste que decide |
|---|---|---|---|
| `VICTORY_ONE_CACHE=1` | mantém a thread que prepara a submissão e as auxiliares dela nos núcleos de um mesmo L3 | o 3600X tem dois CCX; o comentário no código diz "Not measured yet" | A/B na mesma rota; só host, sem preparação |
| `VICTORY_ASYNC_QUEUE=plan` | calcula para onde cada submissão iria com uma fila de compute própria e o que ela esperaria | já está no ini da h1; decide se a fila de verdade (S1) vale | ler a linha do plano na run da h1 |
| `VICTORY_INPUT_RECORD` / `VICTORY_INPUT_PLAY` | grava a entrada por frame do mundo e a reproduz; a reprodução termina a run sozinha | dá carga idêntica entre builds: resolve a comparação "na mesma carga" | gravar uma vez a rota da casa (com o aval do Matt) e reproduzir duas vezes: medir o ruído |
| DLSS Performance | upscaling pelo Streamline | a GPU cai de ~54 para 48–50 ms [V] | ligar na rota de referência |
| `VICTORY_WINDOWS_BAR_MB`, `VICTORY_WC_BAR`, `VICTORY_SEND_BAR` | cópias e janelas escritas pela CPU direto na memória da placa (`D3D12_HEAP_TYPE_GPU_UPLOAD`) | no PC do upstream, num frame capturado: listas 26 em vez de 29 ms da placa, frame 32 em vez de 36; cópias 5,4 → 0,4 ms da placa (mas +5–6 ms na thread de envio) [V, outro PC] | **fora**: a API pede Windows 11 build 26080 ou mais nova, e o PC fica no Windows 10 (decisão do Matt, §3) |
| `VICTORY_LAND_*`, linha "bytes of host copies over the bus" | diagnóstico de quais cópias atravessam o barramento, e em que sentido | aponta cópias que só os shaders escrevem e ninguém lê na CPU | ler a linha na run da h1 (B1) |

---

## 3. Mudanças no ambiente (processo, sem código)

Decisão do Matt (2026-12-03): **o hardware e o sistema ficam como estão**; a meta é caber num setup
médio. Nada de Windows 11 nem de CPU nova.

| Item | Estado |
|---|---|
| P1. Resizable BAR | já ligado no PC (Windows 10). Não muda nada para o layer: a API do D3D12 que o expõe (GPU upload heaps) pede Windows 11 |
| P2. Windows 11 24H2 | **fora** (decisão do Matt) |
| P3. Agendamento de GPU acelerado por hardware (HAGS) | conferir e registrar na medição basal: a NVIDIA avisa que várias filas de compute não se sobrepõem sem ele |
| P4. Plano de energia "Alto desempenho" e nada pesado em segundo plano nas runs | conferir; reduz ruído |
| P5. CPU com mais cache | **fora** (decisão do Matt): espremer o 3600X |

---

## 4. Gaps estruturais (código)

### GPU

**S1. Fila de compute assíncrona.** [V] Tudo roda numa fila direta só. O `two_queues.rs` já calcula
o plano. Falta a fila de verdade, porque uma lista só roda numa fila do seu tipo e o layer grava nas
listas de compute coisas que uma lista de compute não aceita: texturas nos dois estados de leitura
(`0x40 | 0x80`) e cópias de depth gêmeo por passe desenhado. *Efeito:* sobrepor parte dos 47% de
WFI [I: 10–25% da GPU]. *Custo:* alto, só host, sem preparação. *Decide:* a linha do plano na h1.

**S2. Cópias fora da fila de desenho (fila de cópia).** [V, outro PC] As cópias na fila de desenho
levaram 5,4 ms de 30 num frame capturado. O motor de cópia da NVIDIA é independente: cópias numa
fila `COPY` correm ao lado do desenho, e isso funciona no Windows 10 (o código já usa filas de cópia
em outros pontos). *Custo:* médio, só host. *Decide:* relógio da placa por passo antes e depois.

**S3. Ideia E (DXIL original do contêiner).** [V] O tradutor já abre o shader como DXBC e o bitcode
original está na parte `DXIL`. *Efeito:* shaders mais leves e a correção do carro verde [?].
*Quando:* depois do S1, porque hoje os SMs estão a 16% e o shader não é o limite.

### CPU: tradução de listas

**C1. Entradas "outros" e sem nome.** [V] ~78 mil entradas "outros" por frame a ~779 ns cada dão
**~61 ms de CPU por frame** (14% da tradução). Mais ~36–43 mil entradas sem nome de tabelas frescas.
Virar descritor nulo ou cópia barata. *Custo:* baixo, **só host, sem preparação**. *Decide:*
µs por chamada na mesma rota; olhar se algum desenho some.

**C2. d2 e d4: SRV e UAV de buffer lidos da cópia, como o CBV da d1.** [V] A d1 já dá ao shader o
equivalente a um ponteiro para a cópia (uma view crua grande e um deslocamento). Estender a todos
os buffers. *Efeito:* v3 estima d2 em −30% da tradução [I]. *Custo:* muda o tradutor, então uma
preparação de ~1 h, junto com o C3. Pede o bug da d1 sob controle.

**C3. Texturas por índice persistente (bindless total).** [I] Hoje cada tabela fresca cria views no
heap do host por desenho. Se cada textura distinta do título ganhasse **uma** view persistente e o
shader traduzido achasse o índice dela (por uma tabela na GPU), o trabalho por desenho cairia a
quase nada. É a Ideia D levada ao fim: com C2 e C3, `State::tables` (70% da tradução) quase some.
*Custo:* alto; muda o tradutor; o limite de ~1.000.000 descritores da NVIDIA continua valendo.
*Decide:* um protótipo com contadores antes de qualquer run.

### CPU: thread de envio

**E1. Consulta do write watch e guards (15 ms) e refreshes (21 ms, ~7.300 por frame).** [V] Juntos
são metade da thread de envio. Consultar só os intervalos que a submissão usa, em lote, e repartir os
refreshes entre auxiliares no mesmo CCX (com P3/`ONE_CACHE`). *Custo:* médio, só host. *Decide:*
"preparing per frame, the submitting thread" na mesma rota.

**E2. Áudio fora da thread do jogo.** [V] A thread de áudio do jogo passa ~35% do tempo de CPU dela
no nosso áudio (decodificação Opus síncrona em `XApuEnqueueCommand` e reverb). Rende fps só se essa
thread estiver no caminho crítico [?]: medir antes no perfil.

### Barramento

**B1. Não buscar o que a CPU não lê.** [V] O layer traz para a memória do título o que os shaders
escrevem, porque a CPU do título pode ler. A linha de tráfego já separa as cópias que só são
buscadas e nunca enviadas: essas são escritas só por shaders. *Efeito:* parte dos ~340 MB por frame
que voltam [I]. *Custo:* médio, só host. *Decide:* a linha de tráfego da h1, depois o A/B.

---

## 5. Trocar partes inteiras? (a pergunta "e se o victory fosse outra coisa")

| Opção | O que daria | O que custaria | Veredito |
|---|---|---|---|
| **Backend Vulkan no lugar do D3D12** (`VK_EXT_descriptor_heap`, Vulkan 1.4.340; NVIDIA desde o driver 610; o vkd3d-proton o adotou em maio de 2026) | descritores em memória da própria camada, gravados por cópia de bytes; ponteiros de buffer nos shaders | reescrever o lado host (`host.rs`, `descriptor/host.rs`, `draw.rs`: ~29 mil linhas), traduzir para SPIR-V em vez de DXIL, refazer DLSS e o cache de pipelines; meses de correção visual | **agora não.** A d1 já dá aos shaders o efeito de ponteiro de buffer no D3D12. Reabrir só se o C3 bater num limite do D3D12 |
| Traduzir para HLSL e compilar com o DXC (como o XenosRecomp faz com shaders de Xbox 360) | o otimizador completo do LLVM | preparação muito mais lenta; perde o controle fino do bitcode | a Ideia E (o DXIL original) é melhor, se der |
| Reaproveitar listas traduzidas entre frames | pular a tradução de desenhos repetidos | a memória do título muda entre frames; validar custaria quase o mesmo que traduzir [I] | não |
| Reescrever a camada do zero | — | jogaria fora um ano de correção (HLE, cópias, tradutor) | não: o núcleo é o ativo; refatorar no lugar |

**Conclusão:** a arquitetura fica. O caminho é terminar a Ideia D até o bindless (C1→C2→C3),
abrir a fila assíncrona (S1, S2) e cortar o barramento (B1), no hardware que existe.

---

## 6. Gaps de processo

1. **Carga que não se repete.** Comparar por bins de chamadas funciona, mas com ruído. A rota
   gravada (`VICTORY_INPUT_PLAY`) dá a mesma carga build a build. *Ação:* gravar a rota (pede o aval
   do Matt, pela regra de não gravar o input dele) e passar a medir só com ela.
2. **499 interruptores, padrões em dois lugares** (o código e a lista `Base` do launcher). A linha
   `switches:` mostra só o que o launcher passou. *Ação:* gerar do código uma tabela dos interruptores
   com o padrão de cada um e pôr no log os valores efetivos que diferem do padrão.
3. **Build instalada sem descrição.** O launcher mostrava o nome do upstream e o `README.txt` era o
   do Foxhound. *Feito em 2026-12-03:* o launcher 0.9 mostra build, commit, data e SHA-256, lidos de
   `foxyhumanoid-layer.txt`, gerado por `scripts/layer-txt.sh` na instalação de cada build.
4. **Nenhum teste dos scripts de análise.** Se o formato de uma linha do log mudar, `log-bins.py`
   e `log-perf.py` falham calados. *Ação:* testes com um trecho de log de referência no CI.
5. **A preparação confia num arquivo que não sabe de qual exe ele é** (`warm-done.txt`, lição 19 do
   `learnings.md`). *Ação:* pôr o nome do exe na impressão do arquivo, junto da próxima mudança que já
   exija uma preparação, para não custar uma hora a mais.
6. **Uma preparação de ~1 h por mudança de tradutor.** *Ação:* juntar C2, C3 e o que vier do S3
   numa preparação só, e rodá-la à noite.

---

## 7. Ordem de ataque (entra na fase 3)

| # | Item | Tipo | Preparação de 1 h? |
|---|---|---|---|
| 1 | Run da h1 com plano da fila, tráfego e perfil | medição basal | sim (a primeira) |
| 2 | P3/P4 conferidos; ruído de duas runs; rota gravada quando o Matt avisar | processo | não |
| 3 | `ONE_CACHE=1` (A/B) — feito: neutro (R6) | ligar | não |
| 4 | C1 (outros e sem nome como nulo) — feito: descartado (R3) | host | não |
| 5 | B1 (não buscar o que a CPU não lê) | host | não |
| 6 | S2 (cópias na fila de cópia) | host | não |
| 7 | S1 (fila de compute) | host | não |
| 8 | E1 (write watch e refreshes) | host | não |
| 9 | C2 + C3 (bindless) | tradutor | sim, juntos |
| 10 | S3 (Ideia E) | tradutor | sim |

A ordem é por custo e risco, não por tamanho do ganho: os itens só de host vêm primeiro porque cada
um vira uma run de 5 minutos, sem preparação.
