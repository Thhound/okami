# Histórico de contexto do Okami

A partir de 31/12/2026, acrescentar uma entrada por mudança em cada app afetado. Preservar entradas antigas. Revisões compartilhadas devem indicar o componente e os apps impactados. Não copiar dados pessoais, conteúdo de arquivos ou segredos. O histórico acompanha o código e complementa os logs técnicos locais.

## Modelo de entrada

- Data, estado e revisão ou referência
- Contexto e motivo
- Comportamento observado, erro e causa confirmada ou hipótese
- Decisão, alteração e arquivos envolvidos
- Testes executados, resultados e limitações
- Pendências e forma de reversão, quando aplicável

## Aplicativos

- [Cho](cho.md)
- [Fumi](fumi.md)
- [Tana](tana.md)
- [Mado](mado.md)
- [Myaku](myaku.md)
- [Suzu](suzu.md)
- [Obi](obi.md)
- [Koma](koma.md)
- [Hibiki](hibiki.md)
- [Miru](miru.md)

## Diagnóstico local

Os históricos Markdown documentam decisões de engenharia. O executável grava eventos técnicos locais em `$XDG_STATE_HOME/okami/<app>.log` ou `~/.local/state/okami/<app>.log`. A cópia anterior termina em `.log.1`. O limite de cada arquivo é 2 MiB. A pasta usa 0700 e os arquivos usam 0600. O horário é Unix em milissegundos. O campo errno vale zero quando não há código do sistema disponível. Os dados permanecem locais. A fila limitada prioriza a disponibilidade do aplicativo e pode descartar eventos sob carga.
