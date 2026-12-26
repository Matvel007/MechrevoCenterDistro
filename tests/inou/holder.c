// SPDX-License-Identifier: GPL-2.0-only
// Guest-only contention fixture. Reserve one byte inside the synthetic _CRS.
#include <linux/ioport.h>
#include <linux/module.h>

static int __init hold(void)
{
	return request_mem_region(0xd3100100, 1, "test-holder") ? 0 : -EBUSY;
}

static void __exit drop(void)
{
	release_mem_region(0xd3100100, 1);
}
module_init(hold);
module_exit(drop);
MODULE_LICENSE("GPL");
MODULE_DESCRIPTION("INOU guest-only resource contention test");
