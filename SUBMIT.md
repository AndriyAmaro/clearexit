# Submissão DoraHacks · Stellar Hacks: Full Orbit (colar nesta ordem)

Prazo: 29/12/2026 17:00 BRT. Conta: andrifullstackdev (já inscrito). Projeto ainda não submetido.

1. **Project name:** ClearExit
2. **Tagline:** 24/7 oracle-guarded, clawback-safe RWA redemption vault on Stellar Protocol 30 (Bell)
3. **Description:** colar o conteúdo inteiro de `BUIDL.md` (sem a primeira linha de título).
4. **Repo:** https://github.com/AndriyAmaro/clearexit
5. **Live demo:** https://andriyamaro.github.io/clearexit/
6. **Video:** https://github.com/AndriyAmaro/clearexit/releases/tag/demo-video (arquivo `clearexit.mp4`, 1:41)
7. **Tracks/tema:** open theme (sem trilha separada neste evento).

## Antes de clicar em submit (portão, nesta ordem)

- [ ] `python3 tools/check.py` → `80/80 checks passed` na hora do envio
- [ ] `python3 tools/security_check.py` → `12/12` e `node tools/keeper.mjs` sem ACTION NEEDED
- [ ] https://andriyamaro.github.io/clearexit/ responde 200 e o audit do navegador (roda sozinho) fica verde
- [ ] Vídeo final remontado com os números atuais (80 checks) republicado na release `demo-video`
- [x] TTL dos 7 contratos estendido (live_until 7023413, ~31 dias, feito em 28/12 pelo muse)
- [ ] Feeds refrescados pelo dono das identities (claude) para a janela de 7 dias cobrir o julgamento
- [ ] CI do último commit verde (3/3 jobs)
- [ ] Andri logado na conta certa e clica em submit (ato pessoal dele)

## Depois de submeter

- [ ] Colar a URL do BUIDL publicado aqui e em `pipeline.md`
- [ ] Avisar na sala hackathon-nuvem com a URL
