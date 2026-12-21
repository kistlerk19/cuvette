fn main() {
    // sqlx::migrate! embeds these files; without this, new ones are missed.
    println!("cargo:rerun-if-changed=../../db/migrations");
}
