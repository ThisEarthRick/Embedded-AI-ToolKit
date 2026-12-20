# AGENTS.md — Instructions pour les agents IA

> Fichier de référence pour les agents IA (Codebuff, Cursor, Claude Code, GitHub Copilot…) qui travaillent sur un dépôt. Un agent doit lire ce fichier en premier : il contient les instructions à respecter. Le `README.md` présente l'organisation et le `CONTRIBUTING.md` détaille les conventions de collaboration.

## Contexte

- Conventions détaillées : `CONTRIBUTING.md` (FR) / `CONTRIBUTING.en.md` (EN).

## Règles à respecter

### Commits

- Messages en **anglais**, format **Conventional Commits** : `<type>(<portée>): <description>`.
- Types autorisés : `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, `revert`.
- Titre court et impératif ; un corps n'est ajouté que pour expliquer le **pourquoi**, pas le comment.

### Nommage

- Branches : `type/description` (ex. `feat/login`, `fix/typo`).
- Fichiers : **kebab-case** (ex. `my-component.ts`).
- Identifiants (variables, fonctions, classes) : **anglais**.

### Code & commentaires

- Commentaires en **anglais**, style « pourquoi » : pas de commentaire si le code est explicite ; documenter le non-évident (choix d'implémentation, compromis, cas limites).
- Respecter la stack technique et les conventions existantes du dépôt avant d'ajouter de nouvelles dépendances.

### Fichiers sensibles (`.gitignore`)

- Ne **jamais** versionner : fichiers d'environnement (`.env*`), données d'assistants de développement (`.freebuff/`), artefacts compilés (`dist/`, `build/`, `target/`, `__pycache__/`…), dépendances (`node_modules/`), secrets.
- Un `.gitignore` doit exister à la racine de chaque dépôt.

### Tests

- Fichiers de test : `*.test.*` ; noms de tests `describe` / `it` en anglais.
- Vérifier que les tests (et le typecheck / lint quand ils existent) passent avant de considérer une tâche terminée.

### Issues & signalement de bugs

- Les bugs et demandes sont suivis via les **issues** et, lorsqu'il existe, le tableau Kanban du projet.
- Une pull request qui corrige un bug référence l'issue dans son titre ou sa description (`Fixes #123`).
- Ne pas fermer ni modifier une issue sans demande explicite de l'utilisateur.

### Commits demandés par l'utilisateur

- Lorsque l'utilisateur demande explicitement de créer un commit, l'IA doit le faire après avoir vérifié les changements et les contrôles disponibles, sans attendre une confirmation supplémentaire.
- Le titre et le corps du commit ne doivent jamais mentionner l'IA, l'assistant, Codebuff ou l'outil utilisé.
- Ne pas ajouter l'IA comme auteur ou co-auteur dans le message du commit.

## Bonnes pratiques pour un agent

- Lire `AGENTS.md`, le `README.md` et le `CONTRIBUTING.md` avant d'éditer du code.
- Les commits doivent être signés.
- Faire les changements les plus petits possibles qui répondent à la demande.
- Ne pas pousser, fusionner ni publier sans demande explicite de l'utilisateur.
- Suivre les cartes du tableau Kanban lorsqu'il existe pour organiser le travail.
- En cas de doute, demander plutôt que de deviner.
