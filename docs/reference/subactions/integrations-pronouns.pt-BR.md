# Integrations / Pronouns (subações)

Consulta os pronomes que um usuário da Twitch definiu, para uma ação usá-los no texto dela.

## Add Pronouns for User

- Classe: subação
- Código: 15001
- Tipo: PronounsAddForUser
- Categoria: Integrations/Pronouns
- Requisitos: nada (lê uma API pública, sem login)

Consulta os pronomes de um usuário na API alejo.io Twitch Chat Pronouns e os acrescenta aos argumentos como variáveis, como `pronoun` e `pronounSubject`. As subações seguintes podem usá-las.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login da Twitch a consultar. As variáveis são preenchidas primeiro. Vazio: o argumento `userLogin`, `user` ou `userName` da ação. |
| Prefixo | `prefix` | Texto colocado na frente de todo nome de variável, com um ponto: o prefixo `target` resulta em `target.pronoun`. Vazio: sem prefixo. |

### Argumentos

Com um prefixo vazio, estas são acrescentadas. Com um prefixo, cada nome ganha o prefixo e um ponto na frente.

- `userFound`: verdadeiro quando a API devolveu pronomes para o usuário.
- `pronouns`: a forma de exibição, como `(She/Her)`.
- `pronoun`, `pronounSubject`, `pronounObject`, `pronounPossessive`, `pronounPronoun`, `pronounReflexive`:
  as formas do pronome, com inicial maiúscula (por exemplo, `They`, `Them`, `Their`).
- `pronounSubjectLower`, `pronounObjectLower`, `pronounPossessiveLower`, `pronounPronounLower`,
  `pronounReflexiveLower`: as mesmas formas em minúsculas.
- `pronounPastTense`, `pronounPastTenseLower`, `pronounCurrentTense`, `pronounCurrentTenseLower`: as formas
  do verbo que acompanham os pronomes (por exemplo, `Is` e `Was`).
- `pronounPluralLower`: a forma plural em minúsculas, vazia quando não há.
- `pronounLastCached`: quando os valores foram definidos, como data e hora ISO.

### Observações

- A consulta fica em cache na memória por 15 minutos por login, então o mesmo usuário não é consultado de novo logo em seguida.
- Quando o usuário não tem pronomes, a consulta falha ou o login está vazio, `userFound` é falso e os valores
  são os de They/Them (`pronouns` é `(They/Them)`, `pronoun` é `Theirs`).
- O login é convertido para minúsculas antes da consulta.
