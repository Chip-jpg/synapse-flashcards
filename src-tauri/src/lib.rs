mod accents;
mod aid;
mod anki;
mod assets;
mod authoring;
mod cards_csv;
mod cloze;
mod commands;
mod copies;
mod db;
mod exams;
mod export;
// Public for its test of the PDF helper process (`tests/pdf_helper.rs`).
pub mod extract;
mod import;
mod notes;
// Public for its test of the recognition helper process (`tests/ocr_helper.rs`).
mod occlusion;
pub mod ocr;
mod optimizer;
mod pictures;
mod quiz;
mod recognition;
mod retention;
mod scheduler;
mod search;
mod sources;
mod stats;
mod study;
mod suggest;
mod tags;
mod transcript;
mod tutor;
mod vision;
mod webpage;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        // The native "save as" and "open" dialogs used by export and import.
        // Only Rust opens them, so the frontend needs no dialog permission.
        .plugin(tauri_plugin_dialog::init())
        // The database opens lazily on the first command call; see `db::Database`.
        .manage(db::Database::default())
        // A checked backup waiting for the user to confirm a restore.
        .manage(import::ImportState::default())
        // The card suggestion Ollama is working on, so it can be stopped.
        .manage(suggest::Suggesting::default())
        // The card help Ollama is writing, so it can be stopped.
        .manage(aid::Helping::default())
        // The quiz Ollama is writing, so it can be stopped.
        .manage(quiz::Quizzing::default())
        // The tutor request (summary) Ollama is writing, so it can be stopped.
        .manage(tutor::Tutoring::default())
        // The text being read from a picture or scanned pages, so it can be stopped.
        .manage(recognition::Recognising::default())
        // Fitting FSRS parameters, so it can be stopped, and its result.
        .manage(optimizer::Optimizing::default())
        // An Anki package read and waiting for the user to add it.
        .manage(anki::AnkiImports::default())
        .setup(|app| {
            // A backup checked in an earlier run but never confirmed or
            // cancelled (the window closed while Synapse asked) can't be
            // confirmed any more, so its private copy goes now. Rollback
            // copies are left alone.
            if let Ok(workspace) = db::Database::import_workspace(app.handle()) {
                import::discard_staged(&workspace);
            }
            // A kept file whose writing never finished isn't kept.
            if let Ok(store) = db::Database::asset_store(app.handle()) {
                store.remove_partials();
            }
            // Copies *Open original* opened that were in use when Synapse
            // last closed. Before anything can open another.
            copies::remove_opened();
            Ok(())
        })
        // Kept pictures and PDFs, by hash, for the webview (`assets::respond`).
        .register_asynchronous_uri_scheme_protocol(assets::SCHEME, |context, request, responder| {
            let app = context.app_handle().clone();
            let path = request.uri().path().to_string();
            tauri::async_runtime::spawn(async move {
                responder.respond(commands::kept_file(&app, &path).await);
            });
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_decks,
            commands::get_tags,
            commands::set_card_tags,
            commands::tag_flashcards,
            commands::set_note_tags,
            commands::rename_tag,
            commands::merge_tags,
            commands::get_today,
            commands::get_statistics,
            commands::get_archived_decks,
            commands::start_session,
            commands::get_session_card,
            commands::review_card,
            commands::get_tags_due,
            commands::get_tag_card,
            commands::review_tag_card,
            commands::create_deck,
            commands::get_deck_detail,
            commands::create_flashcard,
            commands::create_flashcards,
            commands::update_flashcard,
            commands::create_cloze,
            commands::update_cloze,
            commands::preview_cloze,
            commands::create_occlusion,
            commands::get_occlusion,
            commands::update_occlusion,
            commands::delete_flashcard,
            commands::restore_flashcard,
            commands::restore_deleted_cards,
            commands::restore_flashcards,
            commands::delete_flashcards,
            commands::move_flashcards,
            commands::rename_deck,
            commands::archive_deck,
            commands::unarchive_deck,
            commands::export_data,
            commands::prepare_import,
            commands::confirm_import,
            commands::cancel_import,
            commands::get_notes,
            commands::get_deleted_notes,
            commands::get_deleted_note,
            commands::search_notes,
            commands::search_everything,
            commands::get_note,
            commands::create_note,
            commands::update_note,
            commands::delete_note,
            commands::restore_note,
            commands::import_file,
            commands::get_models,
            commands::suggest_cards,
            commands::stop_suggesting,
            commands::get_scheduling,
            commands::optimize_parameters,
            commands::stop_optimizing,
            commands::apply_parameters,
            commands::reset_parameters,
            commands::get_retention,
            commands::preview_retention,
            commands::set_retention,
            commands::read_cards_csv,
            commands::import_cards_csv,
            commands::export_cards_csv,
            commands::get_card_help,
            commands::stop_card_help,
            commands::quiz_note,
            commands::stop_quiz,
            commands::summarize_note,
            commands::stop_tutor,
            commands::tutor_questions,
            commands::grade_answer,
            commands::socratic_followup,
            commands::read_anki_package,
            commands::import_anki_package,
            commands::cancel_anki_import,
            commands::choose_picture,
            commands::store_picture,
            commands::import_source,
            commands::get_sources,
            commands::get_deleted_sources,
            commands::get_source,
            commands::get_source_pages,
            commands::recognise_picture,
            commands::get_picture_recognition,
            commands::get_pages_to_recognise,
            commands::recognise_source_pages,
            commands::stop_recognition,
            commands::get_vision_models,
            commands::recognise_picture_with_model,
            commands::get_pages_to_recognise_with_model,
            commands::recognise_source_pages_with_model,
            commands::rename_source,
            commands::delete_source,
            commands::restore_source,
            commands::link_note_to_source,
            commands::get_note_source,
            commands::create_note_from_source,
            commands::get_source_notes,
            commands::locate_quotes,
            commands::get_quoted_page,
            commands::search_sources,
            commands::get_searched_page,
            commands::save_source_copy,
            commands::open_source_original,
            // Exam planner
            commands::list_exams,
            commands::create_exam,
            commands::update_exam,
            commands::delete_exam,
            commands::get_exam_plan,
            commands::get_study_calendar
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|_app, event| {
            if let tauri::RunEvent::Exit = event {
                copies::remove_opened();
            }
        });
}
