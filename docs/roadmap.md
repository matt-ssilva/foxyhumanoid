# foxyhumanoid — roteiro (a base do projeto)

Este é o documento que manda no projeto. Toda sessão (humana ou de agente) começa por aqui, segue as
regras da seção 2 e atualiza o painel da seção 3 quando algo muda de estado. Os outros documentos-base:

| Documento | Para quê |
|---|---|
| [`docs/learnings.md`](learnings.md) | placar de builds, descartes e lições (fase 3.4): ler antes de propor qualquer mudança |
| [`docs/gaps.md`](gaps.md) | leitura fria dos gaps e mudanças possíveis (fase 2.1) |
| [`docs/references.md`](references.md) | material de referência e o que tirar de cada um (fase 2.2) |
| [`docs/measurement.md`](measurement.md) | protocolo de medição, critérios, bancada automatizada e regra de aviso (fases 3.1–3.5) |
| [`DISCLAIMER.md`](../DISCLAIMER.md) | aviso legal e estado da arte público (fase 1.2) |

Atualizado em 2026-12-03. Convenção: [V] medido ou lido no código; [I] inferência; [?] não sei.

---

## 1. Meta

**30 fps estáveis** (33,3 ms por frame) no PC de teste, no trajeto da casa, perfil Series S, 1080p,
DLSS desligado nas medições. Depois disso, bugs visuais e então **60 fps** (16,7 ms).
O hardware e o sistema ficam como estão (decisão do Matt): o alvo é um setup médio, não um upgrade.

PC de teste: RTX 3060 Ti 8 GB, Ryzen 5 3600X (6 núcleos, 12 threads, dois CCX), 32 GB DDR4-3200,
Windows 10 19045.

Ponto de partida [V]: **~10 fps** (95–105 ms por frame na perf14/perf16; ~113 ms com a d1 na carga do
foxydillo). Só a GPU leva 54–72 ms por frame e a tradução de listas gasta ~430 ms de CPU por frame
em 5 threads. Para 30 fps, **a GPU precisa cair 45–58%, a thread de envio ~57% e a tradução ~65%,
ao mesmo tempo** (contas em [`gaps.md`](gaps.md) §1). Marcos intermediários: **12 → 15 → 20 → 25 →
30 fps**.

---

## 2. Regras de trabalho (valem em todas as fases)

1. **Desempenho primeiro.** Bug visual não bloqueia nada até a fase 4, a não ser que derrube o jogo ou
   impeça a medição.
2. **Uma mudança de comportamento por interruptor, várias por build** (`VICTORY_*`; decisão do Matt,
   2026-12-04). O paradigma inteiro entra numa build só, cada peça atrás do seu interruptor, e o padrão
   antigo continua disponível para o A/B na mesma build. A preparação de ~1 h é paga uma vez por mudança
   no tradutor, não por build: o shader carrega os dois caminhos e a camada escolhe na hora. Teste: tudo
   ligado contra tudo desligado (3+3); depois desligar uma peça por vez, conforme for preciso, ou ao meio
   se algo quebrar. Cada peça nova falha alto, com o lugar e o dado, nas builds de diagnóstico.
3. **Critério de aceite escrito antes do teste** (em `learnings.md`, na linha da build). Se não bater,
   reverte e registra o descarte com o número.
4. **Comparar só na mesma carga**: bins de chamadas de lista por frame (`scripts/log-bins.py`) ou a
   mesma fase da run (`scripts/log-perf.py --from/--to`). Nunca médias de runs inteiras.
5. **Toda run serve a uma mudança real** e já traz o perfil (`VICTORY_PROFILE`) e as linhas de
   diagnóstico. Não existe rodada só de medição, exceto as da medição basal (3.1).
6. **Tudo vai para o `learnings.md`**: cada run vira uma linha do placar; cada descarte e cada erro de
   processo vira uma lição. Antes de propor algo, conferir se já foi tentado.
7. **A cada ganho real de 2 fps ou mais** (na mesma carga, contra a melhor build aceita), avisar o Matt
   para o teste humano ([`measurement.md`](measurement.md) §6).
8. **Tradutor só quando indispensável.** Mudar `victory-shader` muda a chave do cache: ~3 min de
   tradução e ~55–65 min de pipelines no PC. Juntar todas as mudanças de tradutor numa preparação só.
9. **Operação no PC**: editar o `launcher.ini` só com o launcher fechado (ele regrava o arquivo ao clicar
   Play e ao fechar); conferir o SHA-256 de todo exe copiado (o launcher mostra o hash e a primeira
   linha de cada log o registra); não gravar o input do Matt sem o aval dele (a rota de referência
   depende disso); não mexer nas instalações do foxycat e do foxydillo.
10. **Repositório público**: nada proprietário (`docs/asset-policy.md`); sem README, por decisão do
    Matt; perguntar antes de publicar qualquer coisa derivada do GDK.

---

## 3. Painel

Atualizado em 2026-12-04 ~07:00, depois da noite de runs B1–B2, C1–C5, T1, SA1, SB1, SP1, G1–G2, L1
(`learnings.md` lições 39–43). **Ganho da noite: ~+7% de fps (pressão de memória forçada, padrão no launcher).**

| Item | Estado | Próximo passo |
|---|---|---|
| **1.1** Unificar, testar, verificar | Feito; camadas instaladas: release **h16** (`VICTORY_PRESSURE`, `VICTORY_READBACK_POOL`, `VICTORY_TELL_EARLY`), diagnóstico **h16d**; launcher com `VICTORY_PRESSURE=1` e `VICTORY_READBACK_POOL=1` por padrão e a d1 desligada | Teste visual do Matt com a pressão ligada (texturas chegando mais tarde?) |
| **1.2** Estado da arte no disclaimer | Feito | Atualizar a cada marco |
| **1.3** Launcher com nome e versão | Feito | — |
| **2.1** Gaps | v1 + §0; **corrigido hoje**: a CPU está saturada no total (lição 21); escrita direta na VRAM existe no Windows 10 pelo NVAPI (lição 16), mas o ReBAR não vale para o exe (lição 31) | Proposta 3 (`proposta-3-indirecao.md`) |
| **2.2** Referências | v1 + NVAPI (CPU-visible vidmem), barreiras modernas (layouts válidos na fila de compute), Xenia/vkd3d-proton como precedentes da proposta 3 | — |
| **Ideia E** | **Descartada com dado**: 2.314 de 2.314 shaders com o bitcode trocado por `NOBC` | — |
| **h17** (pacote da CPU) | Nível 1 (censo) feito e medido (§1c, lição 44). Nível 3 primeira forma: sem ganho (§1d). Nível 2 por frames: reprovado, 4,2 contra 13,2 fps; cada proteção custa ~92 µs (§1f, lição 46). Nível 3 de verdade (`VICTORY_LAZY_BACK`, h17h): reprovado, 8,0 contra 13,5 fps; as cópias que mais buscam ficam em memória de views, que ele não aceita (§1g, lição 47) | **F1c agora** (decisão do Matt, 2026-12-04). **Pendente, para voltar depois do F1c:** nível 3 em memória de views (tirar o acesso de todas as views de cada página, dentro das guardas), tirar os retratos do caminho comum e achar o caminho nosso que lê a página (pilha a partir do contexto da falha); ganho estimado +3% a +8%. Depois: armários, rota, F3, porta, redesenho do nível 2 (agrupar proteções vizinhas) |
| **Proposta 3** (indireção total) | F0 (censo) feito; F1a feita e desligada (ganho pequeno, V1); F1b: o caminho pela BVT foi **validado** (4 de 4, MS3–MS6) | **F1c** (BVT de buffers placed, tradutor): liberada pelo teste da BVT |
| **Travamento da d1** | Não resolvido: travou em 10 de 15 runs com a d1; 7 hipóteses descartadas; a causa está nos bytes lidos ao vivo da cópia, não no caminho (lição 38) | d1 desligada; religar só achando o que muda a cópia na placa durante a submissão |
| **Proposta 4** (VRAM pelo NVAPI) | Código na h5 (`VICTORY_CVV`); tabelas na VRAM pioram (S2), scratch neutro (S3) | Parada até o Matt dizer o que o "Resizable BAR" do painel da NVIDIA mostra |
| **Proposta 5** (fila de compute) | Obstáculo contornável pelos layouts das barreiras modernas | Depois da F1c |
| **3.1** Medição basal | Régua nova (h16, release, DLSS Performance, linha `fit`): base sem pressão **86,2 ms / 11,60 fps** a 6 mil desenhos (três builds deram 86,0–86,3); com `VICTORY_PRESSURE=1` **80,4 / 12,44** (a 12 mil: 106,8 contra 121,7 ms). Ruído entre runs ±5% quando a pressão varia: A/B com 3+3 runs | — |
| **3.3** Fluxo automatizado | Funcionando (S1–S4, D1, C1, C2 hoje); `scripts/setini.py` no PC escreve o ini de cada run | Agente Haiku só quando houver build para medir em série |
| **3.5** Aviso a cada +2 fps | +0,8 fps a 6 mil desenhos e +1,2 fps a 12 mil (pressão): abaixo do aviso, mas pede o teste visual | — |
| **4.x** | Bloqueado até 30 fps | — |

### Decisões do Matt (2026-12-03)

1. **Rota gravada:** não na primeira run da h1; o Matt avisa quando gravar.
2. **Ambiente fica como está.** O Resizable BAR já está ligado no Windows 10; o Windows 11 não entra.
   A meta é espremer até caber num setup médio. Os três caminhos de GPU upload heap
   (`VICTORY_WINDOWS_BAR_MB`, `VICTORY_WC_BAR`, `VICTORY_SEND_BAR`) não funcionam pela API do D3D12, que
   pede Windows 11 build 26080. *Atualização do mesmo dia:* o NVAPI dá a mesma memória no Windows 10
   (`VICTORY_CVV`, h5), mas o driver mostra só 224 MB visíveis pela CPU para o exe: o ReBAR não está valendo
   para ele (lição 31).
3. **Runs automáticas no PC:** liberadas depois da rota gravada.
4. **CPU:** fica o Ryzen 5 3600X.

---

## 4. Fases

### Fase 1 — Unificação prática

**1.1 Unificar, testar e verificar.** O foxyhumanoid nasceu do histórico do foxycat (perf2…perf16)
com o delta do foxydillo (Fase 0, d0d, d1, d1b desligada, d1c) por cima. A camada instalada é a **h1**
(commit `0fe8fa1`), com a d1 ligada só para cópias na placa (`VICTORY_MIRROR_CBV_PC=0`).
*Saída da fase:* a h1 roda 4–5 min de cena **sem travar**; a linha `mirror stats` mostra a d1 servindo
constantes; o frame no bin de 65–75 mil chamadas fica **≤ perf14 (95 ms)**, alvo ≤ 88 ms.

**1.2 Estado da arte no disclaimer.** O `DISCLAIMER.md` diz, em inglês e português, o que o projeto é
hoje, os números no PC de teste e os problemas conhecidos.

**1.3 Launcher.** O launcher mostra o nome **foxyhumanoid**, a build que o Play vai abrir (nome,
commit, data, SHA-256 da camada) e o que ela traz, lidos de `foxyhumanoid-layer.txt` ao lado da camada.
O mesmo vai para a primeira linha de todo log.

### Fase 2 — Estruturação organizada

**2.1 Identificação fria de gaps** ([`gaps.md`](gaps.md)): mudanças estruturais (inclusive trocar
partes inteiras da camada, se valer), gaps de código e processos que dá para melhorar sem teste.
Cada item com evidência, efeito esperado, custo e **o teste que decide**.

**2.2 Referências** ([`references.md`](references.md)): projetos e documentos que resolvem o mesmo
problema, o que tirar de cada um e as restrições de licença.

*Saída da fase:* lista priorizada que a fase 3 consome em ordem.

### Fase 3 — Metrificação e ataque aos gaps (até 30 fps)

**3.1 Medição basal** assertiva: onde cada milissegundo vai (CPU por thread, GPU por passo, barramento),
com o ruído conhecido (duas runs iguais).
**3.2 Testes manuais preparatórios**: os que o Matt roda antes da automação (configuração do Windows,
repetibilidade, A/B de interruptores já existentes).
**3.3 Fluxo automatizado**: a rota gravada reproduzida pelo layer (`VICTORY_INPUT_PLAY`, que já existe
e termina a run sozinha), uma run começada sem clique e um resumo por run; um agente simples (modelo
Haiku) instala, roda, coleta, compara e registra; o modelo principal decide e programa.
**3.4 Documentação de ganhos e erros** no `learnings.md`, lida como contexto antes de cada mudança.
**3.5 Aviso a cada +2 fps** para o teste humano.

*Saída da fase:* 30 fps estáveis na carga de referência, confirmados pelo Matt.

### Fase 4 — Depois dos 30 fps

**4.1 Bugs visuais como um todo**: o da d1 (HUD sem texto, camisa preta, flicker), os desenhos
descartados sem pipeline, as pendências antigas (texturas por índice, folhagem, shader
`6b82bc7d22016cb5`, porta da picape, luz e reflexos da casa). Atenção: corrigir desenho que hoje é
descartado **aumenta** o custo do frame; reservar margem.
**4.2 60 fps**: orçamento de 16,7 ms; destravar o limite de 30 fps do próprio jogo; geração de frames
como complemento, não como substituto.
