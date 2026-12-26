import { Link } from "@tanstack/solid-router";
import { createSignal } from "solid-js";
import { FiKey, FiSettings, FiLogOut } from "solid-icons/fi";
import { useDismiss } from "~/hooks";
import { useLogout } from "~/hooks/use-logout";
import CopyableField from "~/components/copyable-field";
import { LoadingSpinner } from "~/components/loading-spinner";
import { CopyableFieldVariant } from "~/utils/color";
import Initials from "~/components/initials";
import { useUserInfoQuery } from "~/hooks/fetch";
import IconSwap from "~/components/motion/icon-swap";
import Presence from "~/components/motion/presence";

const UserDropdown = () => {
	const [isOpen, setIsOpen] = createSignal(false);
	const [dropdownRef, setDropdownRef] = createSignal<HTMLDivElement>();

	useDismiss(dropdownRef, isOpen, () => setIsOpen(false));

	const userInfoQuery = useUserInfoQuery();

	const { logout, isLoggingOut } = useLogout();

	const getDisplayName = () => {
		const user = userInfoQuery.data;
		return user ? `${user.firstName || ""} ${user.lastName || ""}`.trim() || user.email : "User";
	};

	return (
		<div class="relative" ref={setDropdownRef}>
			<button
				type="button"
				aria-expanded={isOpen()}
				onClick={() => {
					setIsOpen(!isOpen());
				}}
				class={`interactive flex items-center gap-2 px-2 md:px-4 py-2 rounded-xs hover:bg-secondary-medium border border-white/10 cursor-pointer ${
					isOpen() ? "bg-secondary-medium" : "bg-secondary-light"
				}`}
			>
				<Initials firstName={userInfoQuery.data?.firstName} lastName={userInfoQuery.data?.lastName} size="sm" />
				<span class="hidden sm:inline text-sm font-medium text-white truncate max-w-32">
					{getDisplayName()}
				</span>
			</button>

			<Presence when={isOpen()} kind="pop">
				<div class="absolute right-0 origin-top-right mt-2 w-[calc(100vw-1rem)] max-w-80 sm:w-80 bg-secondary-medium border border-white/10 rounded-lg shadow-xl overflow-hidden z-50">
					<div class="p-4 border-b border-white/10">
						<div class="flex items-center gap-3 mb-3">
							<Initials
								firstName={userInfoQuery.data?.firstName}
								lastName={userInfoQuery.data?.lastName}
								size="lg"
							/>
							<div class="flex-1 min-w-0">
								<div class="text-white font-medium truncate">
									{userInfoQuery.data?.firstName && userInfoQuery.data?.lastName
										? `${userInfoQuery.data!.firstName} ${userInfoQuery.data!.lastName}`
										: userInfoQuery.data?.email || "Unknown User"}
								</div>
								<div class="text-gray-400 text-sm truncate">
									{userInfoQuery.data?.email || "No email"}
								</div>
							</div>
						</div>

						<CopyableField
							variant={CopyableFieldVariant.Input}
							label="User ID"
							value={userInfoQuery.data?.id || ""}
						/>
					</div>

					<div class="p-2">
						<Link
							to="/profile/api-tokens"
							class="interactive-flat flex items-center gap-3 px-3 py-2 rounded-xs hover:bg-white/5 text-gray-300 hover:text-white"
							onClick={() => setIsOpen(false)}
						>
							<FiKey size={16} />
							<span class="text-sm">API Keys</span>
						</Link>
						<Link
							to={"/profile" as string}
							class="interactive-flat flex items-center gap-3 px-3 py-2 rounded-xs hover:bg-white/5 text-gray-300 hover:text-white"
							onClick={() => setIsOpen(false)}
						>
							<FiSettings size={16} />
							<span class="text-sm">Account Settings</span>
						</Link>
					</div>

					<div class="p-2 border-t border-white/10">
						<button
							onClick={() => logout()}
							disabled={isLoggingOut()}
							class="interactive-flat w-full flex items-center gap-3 px-3 py-2 rounded-xs hover:bg-red-500/10 text-gray-300 hover:text-red-400 cursor-pointer disabled:cursor-default"
						>
							<IconSwap
								active={isLoggingOut()}
								on={<LoadingSpinner size={16} />}
								off={<FiLogOut size={16} />}
							/>
							<span class="text-sm">{isLoggingOut() ? "Logging out..." : "Logout"}</span>
						</button>
					</div>
				</div>
			</Presence>
		</div>
	);
};

export default UserDropdown;
