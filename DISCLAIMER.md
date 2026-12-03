# Disclaimer

**English** · [Português](#aviso-legal)

foxyhumanoid is an unofficial, experimental research project: a fork of
[foxhound](https://github.com/readmet3xt-lab/foxhound) (by way of its forks foxycat and foxydillo), a compatibility layer
that studies how software written for a game console can run on a Windows PC.

- **Not affiliated.** This project is not affiliated with, endorsed, sponsored
  or approved by Microsoft, Xbox, NVIDIA, or any game developer or publisher.
  All product names, trademarks and registered trademarks are the property of
  their respective owners and are used here only to describe compatibility.
- **No proprietary material.** This repository does not contain or distribute
  any game, game asset, console firmware, system software, SDK file, key or
  other proprietary material (see [`docs/asset-policy.md`](docs/asset-policy.md)).
  Everything the layer uses is supplied by the user on their own machine.
- **Your responsibility.** Use it only with software you legally own, and only
  as its license and the law where you live allow. You are solely responsible
  for how you obtain and use any software with this project.
- **No warranty.** The software is provided "as is", without warranty of any
  kind, under the terms of the GNU General Public License v3.0 (sections 15
  and 16 of [`LICENSE`](LICENSE)). It is a work in progress: it may crash,
  render incorrectly, run slowly, corrupt save data or put heavy load on your
  hardware. Use it at your own risk.
- **Licenses.** The code is GPL-3.0 (see [`LICENSE`](LICENSE)); third-party
  components keep their own licenses (see
  [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)).
- **Rights holders.** If you believe something in this repository infringes
  your rights, please open an issue and it will be reviewed and removed if
  appropriate.

### State of the art (2026-12-03)

**What it is.** One program that runs one Xbox Series title (a Unity game) on
a Windows PC: the console's Direct3D 12.X becomes Direct3D 12, the console's
shaders (GFX10) are translated to DXIL, and DLSS can be added through NVIDIA
Streamline. It unites foxycat (CPU work up to its build perf16) and foxydillo
(the "Ideia D": the GPU reads the constants of fresh descriptor tables from a
copy kept on the card, build d1).

**How fast, on the only test PC** (RTX 3060 Ti 8 GB, Ryzen 5 3600X, 32 GB,
Windows 10, Series S profile, 1080p, DLSS off, the house scene):

- About **10 fps** (95–105 ms per frame) with foxycat's best build. In
  foxydillo's own runs the d1 took ~12% off the frame. The united build (h1)
  has not been measured yet.
- The GPU alone takes 54–72 ms per frame, and its front end sits waiting for
  work to drain about 47% of the frame: the limit is serialization, not
  pixels.
- Translating the title's command lists costs ~430 ms of CPU per frame spread
  over 5 threads (~6.2 µs per call); the thread that submits to the card
  works ~70 ms per frame.

**Known problems.** With the d1 on, text and numbers of the game's HUD are
missing and some colors are wrong or flicker. The GPU stopped responding
(device removed) twice when the d1 also served constants from copies in PC
memory; that is off by default. About 2,000 draws per frame are skipped for
lack of a host pipeline, and the title's ray-tracing dispatches are left out.
The process uses ~21 GB of RAM.

**Goal.** 30 fps (the title's own frame cap) on that PC; then the visual
bugs; then 60 fps. The plan is in [`docs/roadmap.md`](docs/roadmap.md), what
was tried and why it stayed or went in [`docs/learnings.md`](docs/learnings.md).

---

## Aviso legal

foxyhumanoid é um projeto de pesquisa experimental e não oficial: um fork do
[foxhound](https://github.com/readmet3xt-lab/foxhound) (pelos forks foxycat e foxydillo), uma camada de
compatibilidade que estuda como software feito para um console de videogame
pode rodar num PC com Windows.

- **Sem vínculo.** Este projeto não tem vínculo com a Microsoft, o Xbox, a
  NVIDIA ou qualquer desenvolvedora ou publicadora de jogos, nem é endossado,
  patrocinado ou aprovado por elas. Nomes de produtos e marcas pertencem aos
  seus donos e aparecem aqui só para descrever compatibilidade.
- **Nenhum material proprietário.** Este repositório não contém nem distribui
  jogos, arquivos de jogos, firmware de console, software de sistema, arquivos
  de SDK, chaves ou qualquer outro material proprietário (veja
  [`docs/asset-policy.md`](docs/asset-policy.md)). Tudo o que a camada usa é
  fornecido pelo próprio usuário, na máquina dele.
- **Responsabilidade do usuário.** Use apenas com software que você possui
  legalmente, e só como a licença dele e a lei do seu país permitem. Você é o
  único responsável por como obtém e usa qualquer software com este projeto.
- **Sem garantia.** O software é fornecido "no estado em que se encontra", sem
  garantia de qualquer tipo, nos termos da GNU General Public License v3.0
  (seções 15 e 16 do [`LICENSE`](LICENSE)). É um trabalho em andamento: pode
  travar, desenhar errado, rodar devagar, corromper saves ou exigir muito do
  seu hardware. Use por sua conta e risco.
- **Licenças.** O código é GPL-3.0 (veja [`LICENSE`](LICENSE)); componentes de
  terceiros mantêm suas próprias licenças (veja
  [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)).
- **Detentores de direitos.** Se você acredita que algo neste repositório viola
  seus direitos, abra uma issue: o pedido será analisado e o conteúdo removido
  se for o caso.

### Estado da arte (2026-12-03)

**O que é.** Um programa que roda um jogo de Xbox Series (um jogo Unity) num
PC com Windows: o Direct3D 12.X do console vira Direct3D 12, os shaders do
console (GFX10) são traduzidos para DXIL e o DLSS pode entrar pelo NVIDIA
Streamline. Ele junta o foxycat (o trabalho de CPU até a build perf16) e o
foxydillo (a "Ideia D": a GPU lê as constantes das tabelas de descritores
frescas de uma cópia mantida na placa, build d1).

**Quão rápido, no único PC de teste** (RTX 3060 Ti 8 GB, Ryzen 5 3600X,
32 GB, Windows 10, perfil Series S, 1080p, DLSS desligado, cena da casa):

- Cerca de **10 fps** (95–105 ms por frame) com a melhor build do foxycat.
  Nas runs do próprio foxydillo, a d1 tirou ~12% do frame. A build unificada
  (h1) ainda não foi medida.
- Só a GPU leva 54–72 ms por frame, e a frente dela fica parada esperando o
  trabalho esvaziar em ~47% do frame: o limite é serialização, não pixel.
- Traduzir as listas de comandos do jogo custa ~430 ms de CPU por frame,
  espalhados em 5 threads (~6,2 µs por chamada); a thread que envia para a
  placa trabalha ~70 ms por frame.

**Problemas conhecidos.** Com a d1 ligada, faltam textos e números na HUD do
jogo e algumas cores saem erradas ou piscam. A GPU parou de responder (device
removed) duas vezes quando a d1 servia constantes também de cópias na memória
do PC; isso fica desligado por padrão. Cerca de 2.000 desenhos por frame são
pulados por falta de pipeline do host, e os dispatches de ray tracing do jogo
ficam de fora. O processo usa ~21 GB de RAM.

**Meta.** 30 fps (o limite de frames do próprio jogo) nesse PC; depois os bugs
visuais; depois 60 fps. O plano está em [`docs/roadmap.md`](docs/roadmap.md);
o que foi tentado, e por que ficou ou saiu, em
[`docs/learnings.md`](docs/learnings.md).
