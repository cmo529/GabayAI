use app::http::handlers::{decks, tags};
use app::models::{Deck, DeckStatus, Tag, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::workflow;

#[laravel::test]
async fn users_can_create_rename_and_delete_tags(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    // Validation errors on empty and overly long names
    app.post("/tags")
        .acting_as(&user)
        .json(json!({ "name": "   " }))
        .await
        .assert_invalid(&["name"]);

    let long_name = "a".repeat(61);
    app.post("/tags")
        .acting_as(&user)
        .json(json!({ "name": long_name }))
        .await
        .assert_invalid(&["name"]);

    // Create a tag
    let created = app
        .post("/tags")
        .acting_as(&user)
        .json(json!({ "name": "  Operating   Systems  " }))
        .await;
    created.assert_ok();
    let created_json = created.json();
    assert_eq!(created_json["created"], true);
    assert_eq!(created_json["tag"]["name"], "Operating Systems");
    assert_eq!(created_json["tag"]["decks_count"], 0);
    let tag_id = created_json["tag"]["id"].as_u64().expect("tag id");

    // Case-insensitive and whitespace-collapsed deduplication
    let duplicate = app
        .post("/tags")
        .acting_as(&user)
        .json(json!({ "name": "operating systems" }))
        .await;
    duplicate.assert_ok();
    let dup_json = duplicate.json();
    assert_eq!(dup_json["created"], false);
    assert_eq!(dup_json["tag"]["id"], tag_id);
    assert_eq!(dup_json["tag"]["name"], "Operating Systems");

    // Second tag to verify duplicate-name check during rename
    let other_tag = Tag::find_or_create_for_user(user.id, "Databases").await?.0;

    let deck = create!(Deck {
        user: &user,
        tag_id: Some(tag_id),
        title: "Virtual Memory",
        model_name: "llama3.2",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;

    // Cannot rename to another existing tag's normalized name
    app.put(route!(tags::update, &other_tag)?)
        .acting_as(&user)
        .from("/dashboard")
        .form([("name", "OPERATING SYSTEMS")])
        .await
        .assert_invalid(&["name"]);

    // Rename succeeds
    let first_tag = Tag::find_or_fail(tag_id).await?;
    app.put(route!(tags::update, &first_tag)?)
        .acting_as(&user)
        .from("/dashboard")
        .form([("name", "OS Internals")])
        .await
        .assert_redirect_to("/dashboard");

    let renamed = Tag::find_or_fail(tag_id).await?;
    assert_eq!(renamed.name, "OS Internals");

    // Delete tag nulls deck.tag_id without deleting the deck
    app.delete(route!(tags::destroy, &renamed)?)
        .acting_as(&user)
        .from("/dashboard")
        .await
        .assert_redirect_to("/dashboard");

    app.assert_database_missing("tags", json!({ "id": tag_id })).await;
    let deck_after = Deck::find_or_fail(deck.id).await?;
    assert_eq!(deck_after.tag_id, None);

    Ok(())
}

#[laravel::test]
async fn users_can_assign_create_and_view_deck_tags(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let _workflows = workflow::fake();

    let (existing_tag, _) = Tag::find_or_create_for_user(user.id, "Computer Networks").await?;

    // Create page exposes tags and initial_tag_id from ?tag=
    app.get(format!("/decks/create?tag={}", existing_tag.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Decks/Create")
        .has_count("tags", 1)
        .equals("tags.0.id", existing_tag.id)
        .equals("tags.0.name", "Computer Networks")
        .equals("initial_tag_id", existing_tag.id);

    // Create deck with existing tag_id
    app.post("/decks")
        .acting_as(&user)
        .form([
            ("title", "TCP Congestion Control"),
            ("tag_id", &existing_tag.id.to_string()),
            ("model_name", "llama3.2"),
            ("raw_notes", "AIMD adjusts cwnd based on packet loss."),
        ])
        .await
        .assert_redirect();

    let deck_one = Deck::first_where(Deck::user_id.eq(user.id) & Deck::title.eq("TCP Congestion Control"))
        .await?
        .expect("deck one created");
    assert_eq!(deck_one.tag_id, Some(existing_tag.id));

    // Create deck with inline tag_name
    app.post("/decks")
        .acting_as(&user)
        .form([
            ("title", "Relational Algebra"),
            ("tag_name", "Database Systems"),
            ("model_name", "llama3.2"),
            ("raw_notes", "Selection, projection, and join operations."),
        ])
        .await
        .assert_redirect();

    let deck_two = Deck::first_where(Deck::user_id.eq(user.id) & Deck::title.eq("Relational Algebra"))
        .await?
        .expect("deck two created");
    let created_tag = Tag::first_where(Tag::user_id.eq(user.id) & Tag::name.eq("Database Systems"))
        .await?
        .expect("inline tag created");
    assert_eq!(deck_two.tag_id, Some(created_tag.id));

    // Import JSON deck with tag_id
    let import_json = json!({
        "cards": [
            { "front": "What is DNS?", "back": "Translates hostnames to IP addresses." }
        ]
    })
    .to_string();

    app.post("/decks/import")
        .acting_as(&user)
        .form([
            ("title", "DNS Basics"),
            ("tag_id", &existing_tag.id.to_string()),
            ("cards_json", &import_json),
        ])
        .await
        .assert_redirect();

    let imported_deck = Deck::first_where(Deck::user_id.eq(user.id) & Deck::title.eq("DNS Basics"))
        .await?
        .expect("imported deck created");
    assert_eq!(imported_deck.tag_id, Some(existing_tag.id));

    // Show page includes deck.tag and tags list
    app.get(route!(decks::show, &deck_one)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Decks/Show")
        .equals("deck.tag_id", existing_tag.id)
        .equals("deck.tag.name", "Computer Networks")
        .has_count("tags", 2);

    // Dashboard includes tags and tag fields on summaries (newest deck first)
    app.get("/dashboard")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Dashboard")
        .has_count("tags", 2)
        .equals("decks.0.id", imported_deck.id)
        .equals("decks.0.tag_id", existing_tag.id)
        .equals("decks.0.tag_name", "Computer Networks");

    Ok(())
}

#[laravel::test]
async fn users_can_update_clear_and_preserve_deck_tags(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (tag_a, _) = Tag::find_or_create_for_user(user.id, "Algorithms").await?;
    let (tag_b, _) = Tag::find_or_create_for_user(user.id, "Compilers").await?;

    let deck = create!(Deck {
        user: &user,
        title: "Dynamic Programming",
        model_name: "llama3.2",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;

    let deck_url = route!(decks::show, &deck)?;

    // Assign tag_a via JSON PUT
    app.put(&deck_url)
        .acting_as(&user)
        .json(json!({
            "title": "Dynamic Programming",
            "description": null,
            "tag_id": tag_a.id
        }))
        .await
        .assert_redirect();

    assert_eq!(Deck::find_or_fail(deck.id).await?.tag_id, Some(tag_a.id));

    // Omitting tag_id preserves existing tag_a
    app.put(&deck_url)
        .acting_as(&user)
        .from(&deck_url)
        .form([("title", "DP & Memoization"), ("description", "Updated")])
        .await
        .assert_redirect_to(&deck_url);

    assert_eq!(Deck::find_or_fail(deck.id).await?.tag_id, Some(tag_a.id));

    // Switch to tag_b via tag_name
    app.put(&deck_url)
        .acting_as(&user)
        .json(json!({
            "title": "DP & Memoization",
            "description": null,
            "tag_name": "Compilers"
        }))
        .await
        .assert_redirect();

    assert_eq!(Deck::find_or_fail(deck.id).await?.tag_id, Some(tag_b.id));

    // Explicit tag_id: null clears the tag
    app.put(&deck_url)
        .acting_as(&user)
        .json(json!({
            "title": "DP & Memoization",
            "description": null,
            "tag_id": null
        }))
        .await
        .assert_redirect();

    assert_eq!(Deck::find_or_fail(deck.id).await?.tag_id, None);

    Ok(())
}

#[laravel::test]
async fn users_cannot_access_or_use_another_users_tags(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let other = User::factory().create().await?;
    let _workflows = workflow::fake();

    let (owner_tag, _) = Tag::find_or_create_for_user(owner.id, "Owner Tag").await?;
    let other_deck = create!(Deck {
        user: &other,
        title: "Other Deck",
        model_name: "llama3.2",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;

    // Cross-tenant tag update/delete returns 404
    app.put(route!(tags::update, &owner_tag)?)
        .acting_as(&other)
        .form([("name", "Hijacked")])
        .await
        .assert_not_found();

    app.delete(route!(tags::destroy, &owner_tag)?)
        .acting_as(&other)
        .await
        .assert_not_found();

    assert_eq!(Tag::find_or_fail(owner_tag.id).await?.name, "Owner Tag");

    // Cannot attach another user's tag_id on create, import, or update
    app.post("/decks")
        .acting_as(&other)
        .from("/decks/create")
        .form([
            ("title", "Cross Tenant Deck"),
            ("tag_id", &owner_tag.id.to_string()),
            ("raw_notes", "Some notes"),
        ])
        .await
        .assert_invalid(&["tag_id"]);

    let import_json = json!({ "cards": [{ "front": "Q", "back": "A" }] }).to_string();
    app.post("/decks/import")
        .acting_as(&other)
        .from("/decks/create")
        .form([
            ("title", "Cross Tenant Import"),
            ("tag_id", &owner_tag.id.to_string()),
            ("cards_json", &import_json),
        ])
        .await
        .assert_invalid(&["tag_id"]);

    app.put(route!(decks::update, &other_deck)?)
        .acting_as(&other)
        .json(json!({
            "title": "Other Deck",
            "description": null,
            "tag_id": owner_tag.id
        }))
        .await
        .assert_invalid(&["tag_id"]);

    assert_eq!(Deck::find_or_fail(other_deck.id).await?.tag_id, None);

    Ok(())
}

#[laravel::test]
async fn guests_cannot_manage_tags(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let (tag, _) = Tag::find_or_create_for_user(owner.id, "Private Tag").await?;

    app.post("/tags")
        .json(json!({ "name": "Guest Tag" }))
        .await
        .assert_unauthorized();

    app.put(route!(tags::update, &tag)?)
        .json(json!({ "name": "Guest Rename" }))
        .await
        .assert_unauthorized();

    app.delete(route!(tags::destroy, &tag)?)
        .header("accept", "application/json")
        .await
        .assert_unauthorized();

    app.assert_database_has("tags", json!({ "id": tag.id })).await;

    Ok(())
}
