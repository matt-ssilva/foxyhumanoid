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
16. **Conferir o requisito de plataforma antes de planejar uma frente.** Os caminhos de escrita direta na
    memória da placa (`VICTORY_WINDOWS_BAR_MB`, `VICTORY_WC_BAR`, `VICTORY_SEND_BAR`) usam GPU upload heaps,
    que pedem Resizable BAR e Windows 11 build 26080 ou mais nova: no Windows 10 do PC de teste eles não
    existem (2026-12-03).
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
