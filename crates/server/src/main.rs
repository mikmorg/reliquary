use anyhow::Result;
use clap::{Parser, Subcommand};
use reliquary_server::{admin, api, config::Config, mail, review};
use std::path::PathBuf;

/// The family archive: the service, and the organiser's commands.
#[derive(Parser)]
#[command(name = "reliquary", version)]
struct Cli {
    /// Where everything is kept
    #[arg(long, env = "RELIQUARY_DATA", default_value = "/var/lib/reliquary", global = true)]
    data: PathBuf,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Set up a new archive
    Init {
        /// The public address, e.g. https://archive.example.org
        #[arg(long)]
        url: String,
        /// What relatives call you, e.g. "Mike"
        #[arg(long)]
        organiser: String,
    },
    /// Run the service
    Serve,
    /// Make a link that lets someone join
    Invite {
        name: String,
        /// Another or a replacement computer for someone who already joined
        #[arg(long)]
        new_computer: bool,
    },
    /// What is waiting for your decision
    Todo,
    /// Look over what relatives keep for the whole family, before the family can see it
    Review {
        #[command(subcommand)]
        what: Option<ReviewCmd>,
    },
    /// Agree to a request
    Yes { number: i64 },
    /// Refuse a request; the reason is shown to the person
    No {
        number: i64,
        #[arg(default_value = "")]
        reason: String,
    },
    /// Bring back something removed with "yes"
    Undo { number: i64 },
    /// How everyone is doing
    Status,
    /// Shut a computer out
    Disconnect { name: String, computer: String },
    /// Edit the family-wide skip rules
    Rules,
    /// Copy someone's files out of the archive
    Get {
        name: String,
        /// As things were at the end of this day, e.g. 2026-12-01
        #[arg(long)]
        as_of: Option<String>,
        /// Only this watched folder
        #[arg(long)]
        folder: Option<String>,
        #[arg(long)]
        to: PathBuf,
    },
    /// Re-read everything stored and compare it with its fingerprint
    Verify {
        /// Only list what is already known to be missing or damaged
        #[arg(long)]
        list: bool,
    },
    /// Send yourself a test email
    TestMail,
    /// Do the once-a-day work now
    #[command(hide = true)]
    Daily,
}

#[derive(Subcommand)]
enum ReviewCmd {
    /// Put a batch into a new folder, with a page to look it over on
    Look {
        number: i64,
        #[arg(long)]
        to: PathBuf,
        /// Only these places in the batch, e.g. 3,7-9
        #[arg(long)]
        only: Option<String>,
        /// Only the page with small pictures, not the files themselves
        #[arg(long)]
        small: bool,
    },
    /// Let the family see these batches; "harmless" means all without a remark
    Show {
        #[arg(required = true)]
        numbers: Vec<String>,
        /// Only these places in the one batch, e.g. 3,7-9
        #[arg(long)]
        only: Option<String>,
        /// Of these, leave alone what was decided already
        #[arg(long, requires = "only")]
        undecided: bool,
    },
    /// Keep these batches between the person and you
    Keep {
        #[arg(required = true)]
        numbers: Vec<String>,
        /// Only these places in the one batch, e.g. 3,7-9
        #[arg(long)]
        only: Option<String>,
        /// Of these, leave alone what was decided already
        #[arg(long, requires = "only")]
        undecided: bool,
    },
    /// Let Claude look over the pictures of one collection, now and from now on
    Auto { name: String, folder: String },
    /// Look over one collection yourself again
    ByHand { name: String, folder: String },
    /// What you kept, in case you change your mind
    Kept,
    /// What Claude let through and you have not looked at
    ByClaude,
}

fn main() {
    let cli = Cli::parse();
    match run(cli) {
        Ok(s) => print!("{s}"),
        Err(e) => {
            eprintln!("{e:#}");
            std::process::exit(1);
        }
    }
}

fn run(cli: Cli) -> Result<String> {
    let d = &cli.data;
    match cli.cmd {
        Cmd::Init { url, organiser } => admin::init(d, &url, &organiser),
        Cmd::Serve => {
            let app = api::App::open(d.clone(), Config::load(d)?)?;
            tokio::runtime::Builder::new_multi_thread().enable_all().build()?.block_on(async move {
                let l = tokio::net::TcpListener::bind(&app.cfg.listen).await?;
                eprintln!("Listening on {}", l.local_addr()?);
                api::serve(app, l).await
            })?;
            Ok(String::new())
        }
        cmd => {
            Config::load(d)?;
            match cmd {
                Cmd::Invite { name, new_computer } => admin::invite(d, &name, new_computer),
                Cmd::Todo => admin::todo(d),
                Cmd::Review { what } => match what {
                    None => review::list(d, false),
                    Some(ReviewCmd::Kept) => review::list(d, true),
                    Some(ReviewCmd::ByClaude) => review::by_claude(d),
                    Some(ReviewCmd::Auto { name, folder }) => review::redirect(d, &name, &folder, true),
                    Some(ReviewCmd::ByHand { name, folder }) => review::redirect(d, &name, &folder, false),
                    Some(ReviewCmd::Look { number, to, only, small }) => review::look(d, number, &to, only.as_deref(), small),
                    Some(ReviewCmd::Show { numbers, only, undecided }) => decide(d, &numbers, only, undecided, true),
                    Some(ReviewCmd::Keep { numbers, only, undecided }) => decide(d, &numbers, only, undecided, false),
                },
                Cmd::Yes { number } => admin::yes(d, number),
                Cmd::No { number, reason } => admin::no(d, number, &reason),
                Cmd::Undo { number } => admin::undo(d, number),
                Cmd::Status => admin::status(d),
                Cmd::Disconnect { name, computer } => admin::disconnect(d, &name, &computer),
                Cmd::Rules => admin::rules(d),
                Cmd::Get { name, as_of, folder, to } => admin::get(d, &name, as_of.as_deref(), &to, folder.as_deref()),
                Cmd::Verify { list } => admin::verify(d, list),
                Cmd::TestMail => {
                    let c = Config::load(d)?;
                    mail::send(d, &c, "Reliquary: a test", "If you can read this, emails work.\n")?;
                    Ok(match &c.mail {
                        Some(m) => format!("Sent to {}.\n", m.to),
                        None => "No [mail] section in the settings yet, so the text went to the \"unsent\" folder.\n".into(),
                    })
                }
                Cmd::Daily => {
                    let app = api::App::open(d.clone(), Config::load(d)?)?;
                    // mail that fails must not keep the rest from being done
                    let sent = reliquary_server::jobs::minute(&app);
                    reliquary_server::jobs::daily(&app)?;
                    sent?;
                    Ok("Done.\n".into())
                }
                Cmd::Init { .. } | Cmd::Serve => unreachable!(),
            }
        }
    }
}

fn decide(d: &std::path::Path, numbers: &[String], only: Option<String>, undecided: bool, show: bool) -> Result<String> {
    match (only, numbers) {
        (None, _) => review::decide(d, numbers, show),
        (Some(only), [n]) => review::decide_only(d, n, &only, undecided, show),
        _ => anyhow::bail!("With --only, name one batch. The places are counted in each batch by itself. Nothing was changed"),
    }
}
