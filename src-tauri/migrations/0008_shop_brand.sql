-- Redesign: the "shop" green becomes the default brand. Installs still on the
-- old default (emerald) move to it; any other preset an admin picked is kept.
UPDATE settings SET value = 'shop' WHERE key = 'theme.brand' AND value = 'emerald';
