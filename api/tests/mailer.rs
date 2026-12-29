use crate::prelude::*;

/// Where the dashboard is served from on cloud, and on self-hosted.
const DASHBOARD_URLS: [&str; 2] = ["https://app.example.com", "https://patr.example.org"];

/// What every email is rendered with, for a dashboard at the given URL.
fn globals(dashboard_url: &str) -> GlobalArgs {
	GlobalArgs {
		dashboard_url: dashboard_url.to_string(),
		..Default::default()
	}
}

/// A sign-up email to the given address.
fn sign_up_email(first_name: &str, email: &str) -> UserSignUpEmail {
	UserSignUpEmail {
		first_name: first_name.to_string(),
		email: email.to_string(),
		otp: "012345".to_string(),
		otp_expiry: constants::OTP_VALIDITY,
	}
}

/// An invite email from the given user to the given workspace.
fn invite_email(invited_by: &str, workspace_name: &str) -> WorkspaceInviteEmail {
	WorkspaceInviteEmail {
		workspace_name: workspace_name.to_string(),
		invited_by: invited_by.to_string(),
		email: "jane+work@example.com".to_string(),
		accept_url:
			"https://app.example.com/accept-invite?inviteId=1&email=jane%2Bwork%40example.com"
				.to_string(),
		expiry: constants::WORKSPACE_INVITE_VALIDITY,
	}
}

/// An email saying that the given user joined the given workspace.
fn invite_accepted_email(member_name: &str, workspace_name: &str) -> WorkspaceInviteAcceptedEmail {
	WorkspaceInviteAcceptedEmail {
		first_name: "Sam".to_string(),
		member_name: member_name.to_string(),
		email: "jane+work@example.com".to_string(),
		workspace_name: workspace_name.to_string(),
	}
}

/// The words of an email's HTML, without the tags, entities or line breaks.
fn html_text(html: &str) -> String {
	let body = &html[html.find("<body").expect("the email has no body")..];
	let mut text = String::new();
	let mut is_tag = false;
	for character in body.chars() {
		match character {
			'<' => is_tag = true,
			'>' => is_tag = false,
			character if !is_tag => text.push(character),
			_ => (),
		}
	}
	normalize(&unescape(&text))
}

/// The HTML with the entities that the emails use for punctuation decoded.
fn unescape(html: &str) -> String {
	html.replace("&#39;", "'")
		.replace("&#38;", "&")
		.replace("&amp;", "&")
}

/// The text on a single line, with single spaces.
fn normalize(text: &str) -> String {
	text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Assert that both versions of an email say all of these things, in order.
fn assert_says(html: &str, text: &str, lines: &[&str]) {
	for (version, content) in [("HTML", html_text(html)), ("plain text", normalize(text))] {
		let mut rest = content.as_str();
		for line in lines {
			let Some(index) = rest.find(line) else {
				panic!("the {version} should say `{line}` here: {rest}");
			};
			rest = &rest[index + line.len()..];
		}
	}
}

/// Assert that both versions of an email link to the given URL, and that they
/// don't link to patr.cloud's dashboard instead.
fn assert_links_to(html: &str, text: &str, url: &str) {
	assert!(
		unescape(html).contains(&format!("href=\"{url}\"")),
		"the button should link to {url}: {html}"
	);
	assert!(
		html_text(html).contains(url),
		"the HTML should spell out {url}: {html}"
	);
	assert!(
		text.split_whitespace().any(|word| word == url),
		"the plain text should link to {url}: {text}"
	);
	for version in [html, text] {
		assert!(!version.contains("app.patr.cloud"), "{version}");
	}
}

/// The pages of the dashboard that an email links to, in order: whatever
/// follows the dashboard's URL, wherever the email names it.
fn dashboard_paths<'a>(content: &'a str, dashboard_url: &str) -> Vec<&'a str> {
	content
		.match_indices(dashboard_url)
		.map(|(index, _)| {
			let path = &content[index + dashboard_url.len()..];
			let end = path
				.find(|character: char| character.is_whitespace() || "\"<".contains(character))
				.unwrap_or(path.len());
			&path[..end]
		})
		.collect()
}

#[test]
fn sign_up_email_links_to_the_dashboard() {
	for dashboard_url in DASHBOARD_URLS {
		let email = sign_up_email("Jane", "jane+work@example.com");
		let globals = globals(dashboard_url);
		let html = email.render_html(&globals).expect("html");
		let text = email.render_text(&globals).expect("text");

		assert_eq!(
			email.render_subject(&globals).expect("subject"),
			"Your Patr sign-up code"
		);
		assert_says(
			&html,
			&text,
			&[
				"Hi Jane,",
				"Use this code to finish creating your Patr account for jane+work@example.com:",
				"012345",
				"Verify Email",
				"This code expires in 15 minutes.",
				"If you didn't ask for this, you can ignore this email. No account is created \
				 without the code.",
			],
		);
		assert_links_to(
			&html,
			&text,
			&format!("{dashboard_url}/sign-up/confirm?otp=012345&email=jane%2Bwork%40example.com"),
		);
	}
}

/// The reset password page reads the address from `email`, and the code from
/// `otp`.
#[test]
fn forgot_password_email_links_to_the_dashboard() {
	for dashboard_url in DASHBOARD_URLS {
		let email = ForgotPasswordEmail {
			first_name: "Jane".to_string(),
			email: "jane+work@example.com".to_string(),
			otp_code: "012345".to_string(),
			otp_expiry: constants::OTP_VALIDITY,
		};
		let globals = globals(dashboard_url);
		let html = email.render_html(&globals).expect("html");
		let text = email.render_text(&globals).expect("text");

		assert_says(
			&html,
			&text,
			&["Hi Jane,", "012345", "This code expires in 15 minutes."],
		);
		assert_links_to(
			&html,
			&text,
			&format!("{dashboard_url}/reset-password?email=jane%2Bwork%40example.com&otp=012345"),
		);
	}
}

#[test]
fn invite_email_names_the_invited_address() {
	let email = invite_email("Sam Doe", "Acme");
	let globals = globals(DASHBOARD_URLS[0]);
	let html = email.render_html(&globals).expect("html");
	let text = email.render_text(&globals).expect("text");

	assert_eq!(
		email.render_subject(&globals).expect("subject"),
		"Sam Doe invited you to Acme on Patr"
	);
	assert_says(
		&html,
		&text,
		&[
			"Hi,",
			"Sam Doe has invited you to join Acme on Patr.",
			"This invite only works for jane+work@example.com, and expires in 7 days.",
			"Accept Invite",
			"If you weren't expecting this, you can ignore this email.",
		],
	);
	assert_links_to(&html, &text, &email.accept_url);
}

#[test]
fn invite_accepted_email_links_to_the_members() {
	for dashboard_url in DASHBOARD_URLS {
		let email = invite_accepted_email("Jane Roe", "Acme");
		let globals = globals(dashboard_url);
		let html = email.render_html(&globals).expect("html");
		let text = email.render_text(&globals).expect("text");

		assert_eq!(
			email.render_subject(&globals).expect("subject"),
			"Jane Roe joined Acme"
		);
		assert_says(
			&html,
			&text,
			&[
				"Hi Sam,",
				"Jane Roe (jane+work@example.com) accepted your invite and joined Acme.",
				"If this isn't who you meant to invite, remove them right away.",
				"View Members",
			],
		);
		assert_links_to(&html, &text, &format!("{dashboard_url}/workspace/members"));
	}
}

/// These emails used to name Patr Cloud's dashboard themselves, so on Patr
/// Cloud they have to link to the pages they always did, and on a self-hosted
/// server to the same pages of its own dashboard. The HTML spells out the
/// button's link under it, so it has the last link twice.
#[test]
fn emails_link_to_the_dashboard_of_their_own_server() {
	for dashboard_url in ["https://app.patr.cloud", DASHBOARD_URLS[1]] {
		let globals = globals(dashboard_url);

		let bill_paid = _BillPaidSuccessfullyEmail {
			first_name: "Jane".to_string(),
			amount: "$12.00".to_string(),
			billing_month: "January".to_string(),
			billing_year: "2026".to_string(),
			workspace_name: "Acme".to_string(),
		};
		let [bill_paid_using_credits, bill_part_paid_using_credits] =
			[true, false].map(|fully_paid| _BillPaidUsingCreditsEmail {
				first_name: "Jane".to_string(),
				total_bill: "$12.00".to_string(),
				workspace_name: "Acme".to_string(),
				fully_paid,
				remaining_credits: "$8.00".to_string(),
				reduced_bill: "$4.00".to_string(),
			});
		let bill_payment_failed = _BillPaymentFailedReminderEmail {
			first_name: "Jane".to_string(),
			month: "1".to_string(),
			year: "2026".to_string(),
			total_charges: "$12.00".to_string(),
			workspace_name: "Acme".to_string(),
			deadline: "15 February 2026".to_string(),
		};
		let card_not_added = _CardNotAddedReminderEmail {
			first_name: "Jane".to_string(),
			workspace_name: "Acme".to_string(),
			total_usage_charges: "$12.00".to_string(),
			deletion_deadline: "15 February 2026".to_string(),
		};
		let domain_added = _DomainAddedEmail {
			first_name: "Jane".to_string(),
			domain_name: "example.com".to_string(),
			workspace_name: "Acme".to_string(),
			domain_id: "0123456789abcdef".to_string(),
			deadline_limit: "30".to_string(),
		};
		let domain_not_verified = _DomainNotVerifiedEmail {
			first_name: "Jane".to_string(),
			domain_name: "example.com".to_string(),
			deadline_days: "30".to_string(),
			domain_id: "0123456789abcdef".to_string(),
		};
		let domain_not_verified_reminder = _DomainNotVerifiedReminderEmail {
			first_name: "Jane".to_string(),
			domain_name: "example.com".to_string(),
			workspace_name: "Acme".to_string(),
			domain_id: "0123456789abcdef".to_string(),
		};
		let domain_verified = _DomainVerifiedEmail {
			first_name: "Jane".to_string(),
			domain_name: "example.com".to_string(),
		};
		let partial_payment = _PartialPaymentSuccessEmail {
			first_name: "Jane".to_string(),
			amount_paid: "$8.00".to_string(),
			workspace_name: "Acme".to_string(),
			total_bill_amount: "$12.00".to_string(),
			remaining_balance: "$4.00".to_string(),
			balance_cleared: false,
			credits_applied: "$0.00".to_string(),
		};
		let payment_failure = _PaymentFailureInvoiceEmail {
			first_name: "Jane".to_string(),
			workspace_name: "Acme".to_string(),
			card_amount_to_be_charged_in_cents: "12.00".to_string(),
			bill_month: "January".to_string(),
			bill_year: "2026".to_string(),
		};
		let payment_success = _PaymentSuccessInvoiceEmail {
			first_name: "Jane".to_string(),
			workspace_name: "Acme".to_string(),
			bill_month: "January".to_string(),
			bill_year: "2026".to_string(),
			total_charge: "$12.00".to_string(),
			card_amount_deducted: "$8.00".to_string(),
			credits_deducted: "$4.00".to_string(),
			credits_remaining: "$0.00".to_string(),
		};
		let purchase_credits = _PurchaseCreditsSuccessEmail {
			first_name: "Jane".to_string(),
			credit_amount: "$20.00".to_string(),
			workspace_name: "Acme".to_string(),
		};
		let runner_disconnected = _RunnerDisconnectedReminderEmail {
			first_name: "Jane".to_string(),
			runner_name: "edge".to_string(),
			workspace_name: "Acme".to_string(),
			runner_id: "fedcba9876543210".to_string(),
		};
		let sign_up_completed = SignUpCompletedEmail {
			first_name: "Jane".to_string(),
		};
		let unverified_domain_delete = _UnverifiedDomainDeleteEmail {
			first_name: "Jane".to_string(),
			domain_name: "example.com".to_string(),
			deadline_limit: "30 days".to_string(),
		};

		for (html, text, paths) in [
			(
				bill_paid.render_html(&globals).expect("html"),
				bill_paid.render_text(&globals).expect("text"),
				vec!["/billing"],
			),
			(
				bill_paid_using_credits.render_html(&globals).expect("html"),
				bill_paid_using_credits.render_text(&globals).expect("text"),
				vec!["/billing"],
			),
			(
				bill_part_paid_using_credits
					.render_html(&globals)
					.expect("html"),
				bill_part_paid_using_credits
					.render_text(&globals)
					.expect("text"),
				vec!["/billing"],
			),
			(
				bill_payment_failed.render_html(&globals).expect("html"),
				bill_payment_failed.render_text(&globals).expect("text"),
				vec!["/billing"],
			),
			(
				card_not_added.render_html(&globals).expect("html"),
				card_not_added.render_text(&globals).expect("text"),
				vec!["/billing"],
			),
			(
				domain_added.render_html(&globals).expect("html"),
				domain_added.render_text(&globals).expect("text"),
				vec!["/domains/0123456789abcdef", "/domains/0123456789abcdef"],
			),
			(
				domain_not_verified.render_html(&globals).expect("html"),
				domain_not_verified.render_text(&globals).expect("text"),
				vec!["/domains/0123456789abcdef"],
			),
			(
				domain_not_verified_reminder
					.render_html(&globals)
					.expect("html"),
				domain_not_verified_reminder
					.render_text(&globals)
					.expect("text"),
				vec!["/domains/0123456789abcdef"],
			),
			(
				domain_verified.render_html(&globals).expect("html"),
				domain_verified.render_text(&globals).expect("text"),
				vec!["/managed-urls"],
			),
			(
				partial_payment.render_html(&globals).expect("html"),
				partial_payment.render_text(&globals).expect("text"),
				vec!["/billing"],
			),
			(
				payment_failure.render_html(&globals).expect("html"),
				payment_failure.render_text(&globals).expect("text"),
				vec!["/billing"],
			),
			(
				payment_success.render_html(&globals).expect("html"),
				payment_success.render_text(&globals).expect("text"),
				vec!["/billing"],
			),
			(
				purchase_credits.render_html(&globals).expect("html"),
				purchase_credits.render_text(&globals).expect("text"),
				vec!["/billing"],
			),
			(
				runner_disconnected.render_html(&globals).expect("html"),
				runner_disconnected.render_text(&globals).expect("text"),
				vec!["/runners/fedcba9876543210"],
			),
			(
				sign_up_completed.render_html(&globals).expect("html"),
				sign_up_completed.render_text(&globals).expect("text"),
				vec![
					"/deployments",
					"/runners",
					"/container-registry",
					"/domains",
					"",
				],
			),
			(
				unverified_domain_delete
					.render_html(&globals)
					.expect("html"),
				unverified_domain_delete
					.render_text(&globals)
					.expect("text"),
				vec!["/domains"],
			),
		] {
			let html_paths = [paths.as_slice(), &paths[paths.len() - 1..]].concat();
			assert_eq!(dashboard_paths(&html, dashboard_url), html_paths, "{html}");
			assert_eq!(dashboard_paths(&text, dashboard_url), paths, "{text}");
		}
	}
}

/// Whoever fills in a form chooses the names, and somebody else gets the email.
#[test]
fn names_cannot_add_markup_lines_or_links() {
	let name = "<a href=\"https://evil.com\">x</a>\r\nBcc: a@evil.com\n\u{2028}www.evil.com\u{85}";
	let globals = globals(DASHBOARD_URLS[0]);

	let sign_up = sign_up_email(name, "jane@example.com");
	let sign_up_without = sign_up_email("Jane", "jane@example.com");
	let invite = invite_email(name, name);
	let invite_without = invite_email("Jane", "Acme");
	let accepted = invite_accepted_email(name, name);
	let accepted_without = invite_accepted_email("Jane", "Acme");

	for (html, text, text_without) in [
		(
			sign_up.render_html(&globals).expect("html"),
			sign_up.render_text(&globals).expect("text"),
			sign_up_without.render_text(&globals).expect("text"),
		),
		(
			invite.render_html(&globals).expect("html"),
			invite.render_text(&globals).expect("text"),
			invite_without.render_text(&globals).expect("text"),
		),
		(
			accepted.render_html(&globals).expect("html"),
			accepted.render_text(&globals).expect("text"),
			accepted_without.render_text(&globals).expect("text"),
		),
	] {
		assert!(!html.contains("<a href=\"https://evil"), "{html}");
		assert_eq!(text.lines().count(), text_without.lines().count(), "{text}");
		for version in [html, text] {
			assert!(!version.contains(['\u{85}', '\u{2028}']), "{version}");
			for link in ["https://evil", "evil.com", "a@evil"] {
				assert!(!version.contains(link), "`{link}` is a link in: {version}");
			}
		}
	}

	for subject in [
		invite.render_subject(&globals).expect("subject"),
		accepted.render_subject(&globals).expect("subject"),
	] {
		assert!(!subject.contains(char::is_control), "{subject}");
		assert!(!subject.contains("evil.com"), "{subject}");
	}
}

#[test]
fn durations_are_written_out() {
	for (duration, expected) in [
		(constants::OTP_VALIDITY, "15 minutes"),
		(constants::WORKSPACE_INVITE_VALIDITY, "7 days"),
		(time::Duration::DAY, "1 day"),
		(time::Duration::HOUR, "1 hour"),
		(time::Duration::hours(36), "36 hours"),
		(time::Duration::minutes(90), "90 minutes"),
		(time::Duration::seconds(45), "45 seconds"),
	] {
		let email = UserSignUpEmail {
			otp_expiry: duration,
			..sign_up_email("Jane", "jane@example.com")
		};
		let text = email
			.render_text(&globals(DASHBOARD_URLS[0]))
			.expect("text");
		assert!(
			text.contains(&format!("This code expires in {expected}.")),
			"{text}"
		);
	}
}
