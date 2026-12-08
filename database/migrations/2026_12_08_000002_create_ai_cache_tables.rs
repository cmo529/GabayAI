use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("quiz_explanation_caches", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.foreign_id("quiz_question_id").constrained().cascade_on_delete();
            table.string("answer_signature").length(128);
            table.text("explanation");
            table.string("ai_provider").length(32);
            table.string("model_name").length(120);
            table.integer("prompt_tokens").default(0);
            table.integer("output_tokens").default(0);
            table.integer("hit_count").default(0);
            table.timestamps();

            table
                .unique(["quiz_question_id", "answer_signature"])
                .name("quiz_explanation_caches_question_answer_unique");
            table.index(["user_id"]);
        })
        .await?;

    tx.schema()
        .create("ai_chunk_caches", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("content_hash").length(64);
            table.string("ai_provider").length(32);
            table.string("model_name").length(120);
            table.string("generation_mode").length(32);
            table.json("payload");
            table.integer("prompt_tokens").default(0);
            table.integer("output_tokens").default(0);
            table.integer("hit_count").default(0);
            table.timestamps();

            table
                .unique(["user_id", "content_hash", "ai_provider", "model_name", "generation_mode"])
                .name("ai_chunk_caches_lookup_unique");
            table.index(["user_id"]);
        })
        .await
}
