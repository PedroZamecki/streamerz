# Traduzir o Streamerz

Você não precisa programar. Um idioma é um único arquivo, e dá para fazer tudo pelo site do GitHub.

## Adicionar um idioma

1. [Faça um fork do repositório](https://github.com/PedroZamecki/streamerz/fork). Escolha seu código: idioma e país,
   como `es_ES` (espanhol, Espanha), `fr_FR`, `de_DE`, `ja_JP`.
2. Copie `assets/locales/en_US.json` para `assets/locales/<code>.json`
   (ou rode `python3 dev/locale.py new es_ES "Español (España)"`, que faz isso por você).
3. Traduza os **valores** (o texto da direita). Nunca mude as chaves da esquerda.
4. Defina `locale.name` como o nome do seu idioma nele mesmo ("Español (España)"): é o que Configurações mostra.
5. Acrescente sua linha na tabela do [README](README.pt-BR.md#idiomas): idioma, código e seu nome com
   o link do seu GitHub. Esse é o seu crédito.
6. Abra um pull request. A CI roda `python3 dev/locale.py check` e diz o que está faltando ou errado.

O Streamerz encontra o arquivo sozinho ao ser compilado: não há código para mexer.

## Traduzir um guia

Os guias em `docs/` são publicados em [streamerz.app/guides](https://streamerz.app/guides/), no idioma de quem
lê quando há tradução. Copie o guia ao lado dele mesmo, com o idioma acrescentado ao nome,
como `docs/AUTOMATION.md` para `docs/AUTOMATION.pt-BR.md`, e traduza o texto. Mantenha a ordem dos títulos,
os links e o código como estão. O site passa a usá-lo a partir da próxima versão; um guia sem tradução
mostra o em inglês.

## Corrigir uma palavra

Abra o arquivo do seu idioma, mude o texto e abra um pull request. Coloque-se na tabela se ainda não estiver
nela.

## Regras

- Mantenha todo `{placeholder}` como está, em qualquer posição: `"{user} joined"` pode virar `"{user} entrou"`.
- `&` sublinha a letra seguinte nos menus: mantenha onde a leitura fique boa, ou escreva `&&` para um `&` de verdade.
- `@` aparece escapado como `@@` em alguns rótulos: mantenha o que o inglês tem.
- Escreva curto, simples e natural, como uma pessoa falaria. A janela é pequena. Sem travessões e sem
  símbolos decorativos (os ícones são desenhados pelo app).
- Nomes de produtos ficam como são (Twitch, Kick, YouTube, TikTok, OBS, Streamer.bot).
- Palavras que quem usa o Streamer.bot conhece (ação, gatilho, subação, fila) devem acompanhar o que as traduções
  dele ou a comunidade usam, quando houver.

## Confira seu trabalho

```sh
python3 dev/locale.py check es_ES     # one language
python3 dev/locale.py check           # all of them
```

Ele lista chaves que faltam ou sobram, marcadores que mudaram e um idioma ausente do README.
Para ver na tela, compile o Streamerz (veja [CONTRIBUTING.md](CONTRIBUTING.md)) e escolha seu idioma em
Configurações.

## Obrigado

Todos que traduziram estão na tabela do [README](README.pt-BR.md#idiomas), e nas notas da versão que
trouxe o idioma de cada um.
