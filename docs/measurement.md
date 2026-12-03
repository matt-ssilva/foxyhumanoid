# foxyhumanoid — medição, testes e automação (fases 3.1–3.5)

Como se mede, o que conta como ganho, o que o Matt testa à mão, como a bancada roda sozinha e quando
o Matt é chamado. v1, 2026-12-03. Convenção: [V] medido ou lido no código; [I] inferência; [?] não sei.

---

## 1. A régua

- **Carga de referência:** a rota da casa, perfil Series S, 1080p, DLSS desligado, janela.
  - Até existir a rota gravada: o Matt faz o trajeto à mão por 4–5 min, e a comparação usa bins de
    chamadas de lista por frame (`scripts/log-bins.py`, bin de 65–75 mil) ou a mesma fase da run
    (`scripts/log-perf.py --from/--to`).
  - **Depois da rota gravada** (`VICTORY_INPUT_RECORD`, uma vez, com o aval do Matt): toda run
    reproduz a rota com `VICTORY_INPUT_PLAY`, e o jogo avança o mundo por um passo fixo por frame
    (`victory-hle/src/modules/gameinput/replay.rs`), então a carga é a mesma build a build.
    A reprodução termina a run sozinha.
- **Número principal:** fps médio na carga de referência (ms por frame no bin, enquanto não houver
  rota). Junto: GPU (relógios da placa), thread de envio, µs por chamada traduzida, MB no barramento,
  espera no present.
- **Ruído:** duas runs iguais da mesma build dão a faixa de ruído. Um ganho só conta acima de
  **2× o ruído**.

---

## 2. Medição basal (3.1)

Uma vez, com a h1 (e de novo a cada marco de fps). Cada run traz no ini:
`VICTORY_RECORD=0`, `VICTORY_ASYNC_QUEUE=plan`, `VICTORY_PROFILE=150,210,15,<logs>/profile-<build>.txt`.

| O quê | De onde | Linha ou ferramenta |
|---|---|---|
| Interruptores efetivos | log | `switches:` no cabeçalho; build e SHA-256 na primeira linha |
| GPU por frame e ocupação | log | `the card's clock per frame` |
| Thread de envio | log | `preparing per frame, the submitting thread` |
| Tradução | log | `list calls translated by threads of ours` |
| Conferências de views | log | `views brought up to date for draws per frame` |
| d1 | log | `mirror stats (VICTORY_MIRROR_CBV=1)` |
| Barramento | log | `bytes of host copies over the bus per frame` |
| Memória nova | log | `new memory waited for` |
| Desenhos pulados | log | `no host pipeline: <motivo> (logged once)` |
| Fila assíncrona (plano) | log | a linha do plano e `of the card's running, the submissions of the title's compute queues` |
| Onde a CPU vai | perfil | `scripts/profile-threads.py` com o `.pdb` da build |
| Onde a GPU vai | Nsight GPU Trace | uma captura por marco (WFI, subcanal, PCIe) |

O resultado vira a tabela basal em `learnings.md` §1 e reordena `gaps.md` §7.

---

## 3. Testes manuais preparatórios (3.2)

Na ordem. Cada um diz o que o Matt faz e quanto tempo leva.

| # | Teste | O Matt faz | Tempo |
|---|---|---|---|
| T0 | **Run da h1** | abre o `Foxyhumanoid.exe`, confere na janela "Layer h1 · 0fe8fa1", aperta Play, **não aperta Skip** na preparação, joga a rota da casa e diz "Feito" com o relógio da tela | ~1 h de preparação (pode ficar sozinho) + 5 min |
| T1 | Conferir o ambiente | Painel de Controle da NVIDIA → Informações do sistema: "Resizable BAR" e versão do driver; Windows → Configurações → Tela → Gráficos: HAGS; plano de energia; modelo da placa-mãe | 5 min, sem jogar |
| T2 | Ruído | repetir a T0 igual | 5 min (sem preparação) |
| T3 | Rota gravada | com o aval dele: uma run com `VICTORY_INPUT_RECORD=<logs>/rota-casa.txt`, fazendo a rota de sempre; o arquivo fica só no PC | 5 min |
| T4 | `VICTORY_ONE_CACHE=1` | uma run com a rota | 5 min |
| T5 | DLSS Performance | uma run com a rota | 5 min |

---

## 4. Critério de aceite

Escrito em `learnings.md` **antes** da run, na linha da build. Padrão:

- **aceita:** fps na carga de referência ≥ melhor build aceita + max(5%, 2× ruído), sem travar,
  sem desenho novo faltando que o Matt note;
- **descartada:** qualquer outra coisa. Reverte (o interruptor volta ao padrão antigo) e registra o
  número no §2 do `learnings.md`.

---

## 5. Fluxo automatizado (3.3)

### O que já existe [V]
- Reprodução da rota que termina a run sozinha (`VICTORY_INPUT_PLAY`, `..._TAIL`).
- Tudo o que se mede já sai no log, e os scripts de análise rodam no Linux.
- Instalação pelo vínculo com o PC, com conferência de SHA-256.

### O que falta
1. **Começar uma run sem clique.** Uma opção do launcher (`--play`: abre, usa as configurações
   salvas e aperta Play) disparada pela ferramenta de uso do computador (pede o Matt liberar o
   acesso ao launcher) ou por uma tarefa agendada do Windows. *A implementar.*
2. **Saber que a run acabou e pegar o log**: o processo termina com a rota; o log fica em `logs\`.
3. **Um resumo por run**: `scripts/log-bins.py` e `log-perf.py` já dão os números; falta juntar
   numa linha pronta para o `learnings.md`.

### O laço
```
modelo principal: escolhe o próximo item do gaps.md §7, escreve o critério, programa, compila
agente simples (Haiku), com um roteiro fixo:
  1. instala a build no PC e confere o SHA-256
  2. confere o launcher.ini (launcher fechado) e os interruptores da run
  3. começa a run com a rota; espera o processo terminar
  4. traz o log e o perfil; roda log-bins / log-perf / profile-threads
  5. escreve a linha no learnings.md e o resumo para o modelo principal
modelo principal: aceita ou descarta; se o ganho for ≥ 2 fps, avisa o Matt (§6)
```
O agente simples nunca muda código nem interruptor fora do cartão da run. O cartão traz: build,
SHA-256 esperado, interruptores, rota, duração e critério.

### Guarda-corpos
- Runs automáticas só nas janelas de horário que o Matt liberar: o jogo ocupa a GPU e a tela.
- Nunca editar o `launcher.ini` com o launcher aberto.
- Uma mudança de comportamento por run.
- Se a run travar a GPU (`device removed`), parar o laço e avisar.

---

## 6. Aviso a cada ganho real (3.5)

Quando uma build aceita fica **≥ 2,0 fps acima da melhor build aceita anterior** na carga de
referência, o Matt recebe um aviso com:

- a build e o que mudou (um interruptor);
- fps antes e depois, e as faixas (GPU, envio, tradução);
- o que olhar na tela (desenho faltando, cor errada);
- como rodar: build já instalada, ini pronto, quantos minutos.

O teste humano confirma o ganho e procura regressão visual. Só então a build vira a "melhor aceita".

---

## 7. Documentação dos ganhos e erros (3.4)

Tudo em `docs/learnings.md`: uma linha por run no placar (§1), cada descarte com o número que o
decidiu (§2) e cada erro de processo como lição (§3). Ler antes de propor qualquer mudança.
