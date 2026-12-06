//! Sends sign-in codes by email, or prints them to the console when SMTP isn't configured.

use anyhow::Context;
use lettre::message::{Mailbox, MultiPart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

use crate::config::Config;

pub enum Mailer {
    Console,
    Smtp(Box<SmtpMailer>),
}

pub struct SmtpMailer {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
    app_name: String,
    code_ttl_minutes: u64,
}

impl Mailer {
    pub fn from_config(config: &Config) -> anyhow::Result<Self> {
        let Some(smtp) = &config.smtp else {
            return Ok(Self::Console);
        };

        let tls = TlsParameters::new(smtp.host.clone()).context("invalid SMTP TLS settings")?;
        let transport = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&smtp.host)
            .port(smtp.port)
            // SMTP_SECURE=true: TLS from the start (port 465). Otherwise upgrade with STARTTLS when offered.
            .tls(if smtp.secure {
                Tls::Wrapper(tls)
            } else {
                Tls::Opportunistic(tls)
            })
            .credentials(Credentials::new(smtp.user.clone(), smtp.pass.clone()))
            .build();

        Ok(Self::Smtp(Box::new(SmtpMailer {
            transport,
            from: smtp
                .from
                .parse()
                .context("EMAIL_FROM is not a valid address")?,
            app_name: config.app_name.clone(),
            code_ttl_minutes: config.auth_code_ttl.as_secs() / 60,
        })))
    }

    pub async fn send_verification_code(&self, email: &str, code: &str) -> anyhow::Result<()> {
        let Self::Smtp(smtp) = self else {
            println!("\n=============================");
            println!("  Auth code for {email}");
            println!("  Code: {code}");
            println!("=============================\n");
            return Ok(());
        };

        let SmtpMailer {
            transport,
            from,
            app_name,
            code_ttl_minutes,
        } = smtp.as_ref();
        let text = format!(
            "Your {app_name} verification code is {code}. It expires in {code_ttl_minutes} minutes."
        );
        let html = format!(
            "<p>Your <strong>{app_name}</strong> verification code is:</p>\
             <p style=\"font-size: 24px; font-weight: 700; letter-spacing: 0.2em;\">{code}</p>\
             <p>This code expires in {code_ttl_minutes} minutes.</p>"
        );

        let message = Message::builder()
            .from(from.clone())
            .to(email.parse().context("invalid recipient address")?)
            .subject(format!("{app_name} sign-in code"))
            .multipart(MultiPart::alternative_plain_html(text, html))?;

        transport
            .send(message)
            .await
            .context("failed to send sign-in email")?;
        Ok(())
    }
}
