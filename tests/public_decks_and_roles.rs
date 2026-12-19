use app::http::handlers::{decks, public_decks};
use app::models::{Deck, DeckStatus, Flashcard, FlashcardProgress, QuizQuestion, Tag, User, UserRole};
use app::workflows::GenerateStudyDeck;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::workflow;

#[laravel::test]
async fn new_and_imported_decks_default_to_private_and_can_be_toggled(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let workflows = workflow::fake();

    app.post("/decks")
        .acting_as(&user)
        .form([
            ("title", "Default Private Deck"),
            ("model_name", "llama3.2"),
            ("raw_notes", "Notes for private deck."),
        ])
        .await
        .assert_redirect();

    let private_deck = Deck::first_where(Deck::title.eq("Default Private Deck"))
        .await?
        .expect("private deck created");
    assert!(!private_deck.is_public);
    workflows.assert_started::<GenerateStudyDeck>();

    let import_json = json!({
        "cards": [{ "front": "What is TLS?", "back": "Transport Layer Security" }]
    })
    .to_string();

    app.post("/decks/import")
        .acting_as(&user)
        .form([
            ("title", "Public Imported Deck"),
            ("is_public", "true"),
            ("cards_json", import_json.as_str()),
        ])
        .await
        .assert_redirect();

    let public_deck = Deck::first_where(Deck::title.eq("Public Imported Deck"))
        .await?
        .expect("public imported deck created");
    assert!(public_deck.is_public);

    // Owner can toggle Private -> Public via dedicated visibility endpoint
    app.patch(format!("/decks/{}/visibility", private_deck.id))
        .acting_as(&user)
        .from("/dashboard")
        .json(json!({ "is_public": true }))
        .await
        .assert_redirect_to("/dashboard");

    assert!(Deck::find_or_fail(private_deck.id).await?.is_public);

    // Owner can toggle Public -> Private via PUT /decks/{deck}
    app.put(route!(decks::update, &private_deck)?)
        .acting_as(&user)
        .from("/dashboard")
        .json(json!({
            "title": "Default Private Deck",
            "description": null,
            "is_public": false
        }))
        .await
        .assert_redirect_to("/dashboard");

    assert!(!Deck::find_or_fail(private_deck.id).await?.is_public);

    Ok(())
}

#[laravel::test]
async fn private_decks_stay_hidden_even_from_admins_and_other_users(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let other = User::factory().create().await?;
    let admin = User::factory().admin().create().await?;

    let private_deck = Deck::factory().for_(Deck::user, &owner).create().await?;
    let card = Flashcard::factory()
        .for_(Flashcard::deck, &private_deck)
        .create()
        .await?;

    for actor in [&other, &admin] {
        app.get(route!(decks::show, &private_deck)?)
            .acting_as(actor)
            .await
            .assert_not_found();

        app.get(format!("/decks/{}/study", private_deck.id))
            .acting_as(actor)
            .await
            .assert_not_found();

        app.get(format!("/decks/{}/quiz", private_deck.id))
            .acting_as(actor)
            .await
            .assert_not_found();

        app.post(format!("/flashcards/{}/reviews", card.id))
            .acting_as(actor)
            .json(json!({ "rating": "good" }))
            .await
            .assert_not_found();

        app.post(format!("/decks/{}/clones", private_deck.id))
            .acting_as(actor)
            .await
            .assert_not_found();

        app.patch(format!("/decks/{}/visibility", private_deck.id))
            .acting_as(actor)
            .json(json!({ "is_public": true }))
            .await
            .assert_not_found();

        app.delete(route!(decks::destroy, &private_deck)?)
            .acting_as(actor)
            .await
            .assert_not_found();
    }

    // Community page must not list private decks
    app.get("/community")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .component("Decks/PublicIndex")
        .has_count("decks.data", 0);

    app.assert_database_has("decks", json!({ "id": private_deck.id })).await;

    Ok(())
}

#[laravel::test]
async fn public_decks_can_be_viewed_studied_cloned_by_anyone_and_deleted_only_by_owner_or_admin(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let other = User::factory().create().await?;
    let admin = User::factory().admin().create().await?;

    let public_deck = Deck::factory().for_(Deck::user, &owner).public().create().await?;
    let card = Flashcard::factory()
        .for_(Flashcard::deck, &public_deck)
        .create()
        .await?;
    let _question = QuizQuestion::factory()
        .for_(QuizQuestion::deck, &public_deck)
        .create()
        .await?;

    // Anyone signed in sees it in Public Library
    app.get("/community")
        .acting_as(&other)
        .await
        .assert_inertia()
        .component("Decks/PublicIndex")
        .has_count("decks.data", 1)
        .equals("decks.data.0.id", public_deck.id)
        .equals("decks.data.0.can_edit", false)
        .equals("decks.data.0.can_delete", false);

    // Admin sees can_delete = true, can_edit = false
    app.get("/community")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .component("Decks/PublicIndex")
        .equals("decks.data.0.can_edit", false)
        .equals("decks.data.0.can_delete", true);

    // Other user can view, export, study, and clone into a private deck
    app.get(route!(decks::show, &public_deck)?)
        .acting_as(&other)
        .await
        .assert_inertia()
        .component("Decks/Show")
        .equals("can.update", false)
        .equals("can.delete", false)
        .equals("can.duplicate", true);

    app.get(format!("/decks/{}/cards/export", public_deck.id))
        .acting_as(&other)
        .await
        .assert_ok();

    app.post(format!("/decks/{}/clones", public_deck.id))
        .acting_as(&other)
        .await
        .assert_redirect();

    let cloned = Deck::first_where(Deck::user_id.eq(other.id))
        .await?
        .expect("cloned deck created");
    assert!(!cloned.is_public);
    assert_eq!(cloned.title, public_deck.title);
    assert_eq!(
        Flashcard::query()
            .filter(Flashcard::deck_id.eq(cloned.id))
            .count()
            .await?,
        1
    );
    assert_eq!(
        QuizQuestion::query()
            .filter(QuizQuestion::deck_id.eq(cloned.id))
            .count()
            .await?,
        1
    );

    // Neither other user nor admin can edit another user's public deck
    for non_owner in [&other, &admin] {
        app.put(route!(decks::update, &public_deck)?)
            .acting_as(non_owner)
            .json(json!({ "title": "Unauthorized Edit" }))
            .await
            .assert_forbidden();

        app.patch(format!("/decks/{}/visibility", public_deck.id))
            .acting_as(non_owner)
            .json(json!({ "is_public": false }))
            .await
            .assert_forbidden();
    }

    // Regular non-owner user CANNOT delete a public deck
    app.delete(route!(decks::destroy, &public_deck)?)
        .acting_as(&other)
        .await
        .assert_forbidden();

    app.assert_database_has("decks", json!({ "id": public_deck.id })).await;

    // Admin CAN delete another user's public deck
    app.delete(route!(decks::destroy, &public_deck)?)
        .acting_as(&admin)
        .await
        .assert_redirect_to(route!(public_decks::index)?);

    app.assert_database_missing("decks", json!({ "id": public_deck.id }))
        .await;
    app.assert_database_missing("flashcards", json!({ "id": card.id }))
        .await;

    Ok(())
}

#[laravel::test]
async fn owner_can_delete_their_own_public_deck(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let public_deck = Deck::factory().for_(Deck::user, &owner).public().create().await?;

    app.delete(route!(decks::destroy, &public_deck)?)
        .acting_as(&owner)
        .await
        .assert_redirect_to("/dashboard");

    app.assert_database_missing("decks", json!({ "id": public_deck.id }))
        .await;

    Ok(())
}

#[laravel::test]
async fn public_deck_flashcard_reviews_isolate_per_user_spaced_repetition(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let learner = User::factory().create().await?;

    let deck = create!(Deck {
        user: &owner,
        title: "Shared Biology",
        is_public: true,
        model_name: "llama3.2",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;

    let card = Flashcard::factory().for_(Flashcard::deck, &deck).create().await?;

    // Learner reviews the card as "good" -> scheduled 1 day out for learner ONLY
    app.post(format!("/flashcards/{}/reviews", card.id))
        .acting_as(&learner)
        .json(json!({ "rating": "good" }))
        .await
        .assert_ok();

    let learner_progress = FlashcardProgress::first_where(
        FlashcardProgress::user_id.eq(learner.id) & FlashcardProgress::flashcard_id.eq(card.id),
    )
    .await?
    .expect("learner progress created");
    assert_eq!(learner_progress.repetitions, 1);
    assert_eq!(learner_progress.interval_days, 1);

    // Owner's base card and due count remain untouched (1 due card for owner, 0 for learner)
    let base_card = Flashcard::find_or_fail(card.id).await?;
    assert_eq!(base_card.repetitions, 0);
    assert_eq!(base_card.interval_days, 0);

    app.get("/community")
        .acting_as(&learner)
        .await
        .assert_inertia()
        .equals("decks.data.0.due_cards", 0);

    app.get("/dashboard")
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("decks.0.due_cards", 1);

    Ok(())
}

#[laravel::test]
async fn only_admins_can_access_admin_panel_and_change_roles(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let regular = User::factory().create().await?;

    app.get("/admin/users").acting_as(&regular).await.assert_forbidden();

    app.patch(format!("/admin/users/{}/role", admin.id))
        .acting_as(&regular)
        .json(json!({ "role": "user" }))
        .await
        .assert_forbidden();

    app.get("/admin/users")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .component("Admin/Users")
        .equals("stats.total_users", 2)
        .equals("stats.admin_count", 1);

    // Admin cannot change their own role
    app.patch(format!("/admin/users/{}/role", admin.id))
        .acting_as(&admin)
        .json(json!({ "role": "user" }))
        .await
        .assert_forbidden();

    // Admin can promote regular user to admin and demote back
    app.patch(format!("/admin/users/{}/role", regular.id))
        .acting_as(&admin)
        .from("/admin/users")
        .json(json!({ "role": "admin" }))
        .await
        .assert_redirect_to("/admin/users");

    assert_eq!(User::find_or_fail(regular.id).await?.role, UserRole::Admin);

    app.patch(format!("/admin/users/{}/role", regular.id))
        .acting_as(&admin)
        .from("/admin/users")
        .json(json!({ "role": "user" }))
        .await
        .assert_redirect_to("/admin/users");

    assert_eq!(User::find_or_fail(regular.id).await?.role, UserRole::User);

    Ok(())
}

#[laravel::test]
async fn public_library_includes_tags_merges_by_name_and_filters_or_searches_by_tag(
    app: Application,
) -> laravel::Result<()> {
    let owner_a = User::factory().create().await?;
    let owner_b = User::factory().create().await?;
    let viewer = User::factory().create().await?;

    let bio_a = Tag::find_or_create_for_user(owner_a.id, "Biology").await?.0;
    let private_tag = Tag::find_or_create_for_user(owner_a.id, "Private Only").await?.0;
    let bio_b = Tag::find_or_create_for_user(owner_b.id, "biology").await?.0;
    let history_b = Tag::find_or_create_for_user(owner_b.id, "History").await?.0;

    let cell_deck = create!(Deck {
        user: &owner_a,
        tag_id: Some(bio_a.id),
        title: "Cell Structure",
        description: Some("Organelles and membranes".to_owned()),
        is_public: true,
        model_name: "llama3.2",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;

    let _private_deck = create!(Deck {
        user: &owner_a,
        tag_id: Some(private_tag.id),
        title: "Secret Draft",
        description: Some("Private notes".to_owned()),
        is_public: false,
        model_name: "llama3.2",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;

    let genetics_deck = create!(Deck {
        user: &owner_b,
        tag_id: Some(bio_b.id),
        title: "Genetics 101",
        description: Some("DNA replication".to_owned()),
        is_public: true,
        model_name: "llama3.2",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;

    let history_deck = create!(Deck {
        user: &owner_b,
        tag_id: Some(history_b.id),
        title: "World War II",
        description: Some("Twentieth century events".to_owned()),
        is_public: true,
        model_name: "llama3.2",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;

    app.get("/community?sort=title")
        .acting_as(&viewer)
        .await
        .assert_inertia()
        .component("Decks/PublicIndex")
        .has_count("decks.data", 3)
        .equals("total_public_decks", 3)
        .equals("scoped_public_decks", 3)
        .equals("decks.data.0.id", cell_deck.id)
        .equals("decks.data.0.tag_name", "Biology")
        .equals("decks.data.1.id", genetics_deck.id)
        .equals("decks.data.1.tag_name", "biology")
        .equals("decks.data.2.id", history_deck.id)
        .equals("decks.data.2.tag_name", "History")
        .has_count("tags", 2)
        .equals("tags.0.normalized_name", "biology")
        .equals("tags.0.decks_count", 2)
        .equals("tags.1.normalized_name", "history")
        .equals("tags.1.decks_count", 1);

    app.get("/community?tag=Biology&sort=title")
        .acting_as(&viewer)
        .await
        .assert_inertia()
        .equals("filters.tag", "biology")
        .has_count("decks.data", 2)
        .equals("decks.data.0.id", cell_deck.id)
        .equals("decks.data.1.id", genetics_deck.id);

    app.get("/community?q=biology&sort=title")
        .acting_as(&viewer)
        .await
        .assert_inertia()
        .has_count("decks.data", 2)
        .equals("decks.data.0.id", cell_deck.id)
        .equals("decks.data.1.id", genetics_deck.id);

    app.get("/community?tag=biology&q=Cell")
        .acting_as(&viewer)
        .await
        .assert_inertia()
        .has_count("decks.data", 1)
        .equals("decks.data.0.id", cell_deck.id)
        .equals("decks.data.0.tag_name", "Biology");

    app.get("/community?tag=Private+Only")
        .acting_as(&viewer)
        .await
        .assert_inertia()
        .has_count("decks.data", 0);

    app.get("/community?q=Private+Only")
        .acting_as(&viewer)
        .await
        .assert_inertia()
        .has_count("decks.data", 0);

    app.get("/community?mine=1")
        .acting_as(&owner_a)
        .await
        .assert_inertia()
        .equals("total_public_decks", 3)
        .equals("scoped_public_decks", 1)
        .has_count("decks.data", 1)
        .equals("decks.data.0.id", cell_deck.id)
        .equals("decks.data.0.tag_name", "Biology")
        .has_count("tags", 1)
        .equals("tags.0.normalized_name", "biology")
        .equals("tags.0.decks_count", 1);

    Ok(())
}
